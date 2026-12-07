use tokio::sync::watch;

pub fn both(first: watch::Receiver<bool>, second: watch::Receiver<bool>) -> watch::Receiver<bool> {
    let (sender, receiver) = watch::channel(*first.borrow() && *second.borrow());
    tokio::spawn(async move {
        let (mut first, mut second) = (first, second);
        loop {
            tokio::select! {
                changed = first.changed() => if changed.is_err() { break },
                changed = second.changed() => if changed.is_err() { break },
                _ = sender.closed() => break,
            }
            let open = *first.borrow_and_update() && *second.borrow_and_update();
            sender.send_replace(open);
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    async fn settles_on(gate: &mut watch::Receiver<bool>, expected: bool) {
        tokio::time::timeout(
            Duration::from_secs(2),
            gate.wait_for(|open| *open == expected),
        )
        .await
        .expect("the gate did not settle")
        .unwrap();
    }

    #[tokio::test]
    async fn opens_only_while_both_inputs_are_open() {
        let (first, first_rx) = watch::channel(true);
        let (second, second_rx) = watch::channel(true);
        let mut gate = both(first_rx, second_rx);
        assert!(*gate.borrow());

        second.send_replace(false);
        settles_on(&mut gate, false).await;
        first.send_replace(false);
        second.send_replace(true);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!*gate.borrow());
        first.send_replace(true);
        settles_on(&mut gate, true).await;
    }

    #[tokio::test]
    async fn starts_closed_when_an_input_is_closed() {
        let (_first, first_rx) = watch::channel(true);
        let (_second, second_rx) = watch::channel(false);
        assert!(!*both(first_rx, second_rx).borrow());
    }

    #[tokio::test]
    async fn sync_pauses_within_half_a_second_of_the_switch_and_resumes_on_ethernet() {
        use crate::network::kind::NetworkKind;
        use crate::network::policy::NetworkPolicy;

        let policy = NetworkPolicy::new(false, true);
        policy.set_network(NetworkKind::Cellular);
        let (_foreground, foreground_rx) = watch::channel(true);
        let mut gate = both(foreground_rx, policy.subscribe_allowed());
        assert!(*gate.borrow());

        let started = std::time::Instant::now();
        policy.set_only_on_wifi(true);
        tokio::time::timeout(Duration::from_millis(500), gate.wait_for(|open| !*open))
            .await
            .expect("sync did not pause within 0.5 s")
            .unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));

        policy.set_network(NetworkKind::Ethernet);
        settles_on(&mut gate, true).await;
    }
}
