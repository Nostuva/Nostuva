use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use tokio::sync::{oneshot, watch};
use webkit2gtk::{
    AuthenticationRequestExt, FileChooserRequestExt, NavigationPolicyDecision,
    NavigationPolicyDecisionExt, PermissionRequestExt, PolicyDecision, PolicyDecisionExt,
    PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt, URIRequestExt,
    URIResponseExt, WebView, WebViewExt,
};

use super::super::capture::CaptureCancellation;
use super::super::validation::{html_mime, page_url};
use super::admission::NavigationAdmission;

pub(super) type PendingPolicies = Rc<RefCell<Vec<oneshot::Receiver<()>>>>;

#[derive(Clone, Default)]
pub(super) struct PageState {
    pub settled: bool,
    pub failure: Option<String>,
    pub requires_https: bool,
    pub prepared: bool,
    pub has_document: bool,
}

impl PageState {
    pub(super) fn prepared(url: &str) -> Self {
        Self {
            prepared: true,
            ..Self::requested(url)
        }
    }

    pub(super) fn requested(url: &str) -> Self {
        Self {
            requires_https: page_url(url).is_ok_and(|url| url.scheme() == "https"),
            ..Self::default()
        }
    }
}

#[derive(Clone)]
struct NavigationGuard {
    state: watch::Sender<PageState>,
    cancellation: CaptureCancellation,
    pending: PendingPolicies,
    admission: NavigationAdmission,
}

pub(super) fn secure_view(
    view: &WebView,
    state: watch::Sender<PageState>,
    cancellation: CaptureCancellation,
    admission: NavigationAdmission,
) -> PendingPolicies {
    let guard = NavigationGuard {
        state,
        cancellation,
        pending: PendingPolicies::default(),
        admission,
    };
    let pending = guard.pending.clone();
    view.connect_decide_policy(move |_, decision, kind| {
        if guard.cancellation.is_cancelled() {
            decision.ignore();
            return true;
        }
        match kind {
            PolicyDecisionType::NavigationAction => guard.navigate(decision),
            PolicyDecisionType::Response => check_response(decision, &guard.state),
            _ => decision.ignore(),
        }
        true
    });
    deny_interaction(view);
    pending
}

impl NavigationGuard {
    fn navigate(&self, decision: &PolicyDecision) {
        let url = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(|navigation| navigation.navigation_action())
            .and_then(|action| action.request())
            .and_then(|request| request.uri());
        let Some(url) = url else {
            decision.ignore();
            refuse_navigation(&self.state, "Capture navigation has no URL");
            return;
        };
        if reqwest::Url::parse(&url)
            .is_ok_and(|url| matches!(url.scheme(), "data" | "blob" | "about"))
        {
            decision.ignore();
            return;
        }
        let guard = self.clone();
        let decision = decision.clone();
        let requires_https = guard.state.borrow().requires_https;
        let cancellation = guard.cancellation.clone();
        let admission = guard.admission.clone();
        let resolver = tauri::async_runtime::spawn(async move {
            public_navigation(&url, requires_https, cancellation, admission).await
        });
        let (send, receive) = oneshot::channel();
        self.pending.borrow_mut().push(receive);
        glib::MainContext::default().spawn_local(async move {
            let result = tokio::select! {
                biased;
                _ = guard.cancellation.cancelled() => None,
                result = resolver => result.ok(),
            };
            let healthy = guard.state.borrow().failure.is_none();
            match result {
                Some(Ok(_)) if !guard.cancellation.is_cancelled() && healthy => {
                    decision.use_();
                }
                _ => {
                    decision.ignore();
                    refuse_navigation(
                        &guard.state,
                        "Capture refused a non-public or invalid navigation",
                    );
                }
            }
            let _ = send.send(());
        });
    }
}

async fn public_navigation(
    url: &str,
    requires_https: bool,
    cancellation: CaptureCancellation,
    admission: NavigationAdmission,
) -> Result<bool, String> {
    let parsed = page_url(url)?;
    if requires_https && parsed.scheme() != "https" {
        return Err("Capture refused an HTTPS downgrade".into());
    }
    tokio::select! {
        biased;
        _ = cancellation.cancelled() => return Err("Capture navigation cancelled".into()),
        result = admission.check(parsed.as_str()) => { result?; }
    }
    Ok(parsed.scheme() == "https")
}

fn check_response(decision: &PolicyDecision, state: &watch::Sender<PageState>) {
    let Some(response) = decision.downcast_ref::<ResponsePolicyDecision>() else {
        decision.ignore();
        return;
    };
    if response.is_main_frame_main_resource()
        && !response
            .response()
            .and_then(|response| response.mime_type())
            .is_some_and(|mime| html_mime(&mime))
    {
        decision.ignore();
        refuse_navigation(state, "Capture requires an HTML page");
    } else {
        decision.use_();
    }
}

fn deny_interaction(view: &WebView) {
    view.connect_create(|_, _| None);
    view.connect_enter_fullscreen(|_| true);
    view.connect_print(|_, _| true);
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_show_notification(|_, _| true);
    view.connect_run_file_chooser(|_, request| {
        request.cancel();
        true
    });
    view.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    view.connect_authenticate(|_, request| {
        request.cancel();
        true
    });
    view.connect_script_dialog(|_, dialog| {
        match dialog.dialog_type() {
            webkit2gtk::ScriptDialogType::Confirm => dialog.confirm_set_confirmed(false),
            webkit2gtk::ScriptDialogType::BeforeUnloadConfirm => dialog.confirm_set_confirmed(true),
            _ => {}
        }
        true
    });
}

fn refuse_navigation(state: &watch::Sender<PageState>, message: &str) {
    let browsing = {
        let current = state.borrow();
        current.prepared && current.has_document
    };
    if !browsing {
        fail(state, message);
    }
}

pub(super) fn fail(state: &watch::Sender<PageState>, message: &str) {
    state.send_modify(|value| {
        if value.failure.is_none() {
            value.failure = Some(message.into());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_requested_https_url_refuses_a_first_redirect_downgrade() {
        let state = PageState::requested("https://capture.example.invalid/");
        let result = public_navigation(
            "http://capture.example.invalid/redirect",
            state.requires_https,
            CaptureCancellation::default(),
            NavigationAdmission::default(),
        )
        .await;
        assert_eq!(result.unwrap_err(), "Capture refused an HTTPS downgrade");
    }
}
