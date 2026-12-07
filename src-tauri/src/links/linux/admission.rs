use super::super::validation::page_url;

#[derive(Clone, Default)]
pub(super) struct NavigationAdmission {
    #[cfg(all(test, feature = "link-capture-native-tests"))]
    fixture_origin: Option<String>,
}

impl NavigationAdmission {
    pub(super) async fn check(&self, value: &str) -> Result<(), String> {
        let url = page_url(value)?;
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        if self.fixture_origin.as_deref() == Some(url.origin().ascii_serialization().as_str()) {
            return Ok(());
        }
        nostuva_page_details::resolve_public_url(url.as_str())
            .await
            .map_err(|_| "Capture refused a non-public or invalid navigation".to_string())?;
        Ok(())
    }

    #[cfg(all(test, feature = "link-capture-native-tests"))]
    pub(super) fn fixture(origin: &str) -> Result<Self, String> {
        let url = page_url(origin)?;
        if url.scheme() != "http" || url.host_str() != Some("127.0.0.1") {
            return Err("Native fixture requires one exact HTTP loopback origin".into());
        }
        Ok(Self {
            fixture_origin: Some(url.origin().ascii_serialization()),
        })
    }

    pub(super) fn filter_rules(&self, rules: Vec<serde_json::Value>) -> String {
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        let mut rules = rules;
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        if let Some(origin) = &self.fixture_origin {
            let origin = origin.replace('.', r"\.");
            rules.push(serde_json::json!({
                "trigger": {"url-filter": format!("^{origin}/")},
                "action": {"type":"ignore-previous-rules"}
            }));
        }
        serde_json::Value::Array(rules).to_string()
    }
}
