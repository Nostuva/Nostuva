use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iroh::EndpointId;

use super::invites::{Invite, INVITE_LIFETIME};
use super::*;

const KEYING: [u8; 32] = [4; 32];

struct TestHost {
    approve: bool,
    outcomes: Mutex<Vec<Result<(), Refusal>>>,
}

impl TestHost {
    fn new(approve: bool) -> Arc<Self> {
        Arc::new(Self {
            approve,
            outcomes: Mutex::new(Vec::new()),
        })
    }

    fn outcomes(&self) -> Vec<Result<(), Refusal>> {
        self.outcomes.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl InviterHost for TestHost {
    async fn approve(&self, request: &JoinRequest, check: &str) -> bool {
        assert_eq!(check, "0042");
        assert_eq!(request.device_name, "Pixel");
        self.approve
    }

    async fn welcome(
        &self,
        _joiner: EndpointId,
        _seen_at: Vec<SocketAddr>,
        _request: &JoinRequest,
    ) -> Result<Welcome, String> {
        let master = ed25519_dalek::SigningKey::from_bytes(&[5; 32]);
        Ok(Welcome {
            master_secret: master.to_bytes(),
            master_pub: master.verifying_key().to_bytes(),
            x25519_pub: [6; 32],
            sync_enc_key: [7; 32],
            device_index: 42,
            inviter_name: "Laptop".to_string(),
            inviter_platform: "linux".to_string(),
            relay_url: None,
        })
    }

    fn finished(&self, _request: &JoinRequest, outcome: Result<(), Refusal>) {
        self.outcomes.lock().unwrap().push(outcome);
    }
}

fn code_for(invite: &Invite) -> code::PairingCode {
    code::PairingCode {
        endpoint_id: iroh::SecretKey::generate().public(),
        relay_url: None,
        addrs: Vec::new(),
        invite_id: invite.id,
        secret: *invite.secret,
    }
}

fn peer() -> Peer {
    Peer {
        endpoint: iroh::SecretKey::generate().public(),
        seen_at: Vec::new(),
    }
}

/// Runs one pairing over in-memory streams; `keying` is what the new device derived.
async fn pair(
    invites: &Invites,
    code: &code::PairingCode,
    keying: [u8; 32],
) -> (Result<Welcome, JoinError>, Result<(), String>) {
    let (joiner_io, inviter_io) = tokio::io::duplex(16 * 1024);
    let (mut joiner_read, mut joiner_write) = tokio::io::split(joiner_io);
    let (mut inviter_read, mut inviter_write) = tokio::io::split(inviter_io);
    let joiner = async {
        let welcome = ask(
            &mut joiner_write,
            &mut joiner_read,
            code,
            &keying,
            "Pixel",
            "android",
        )
        .await;
        if welcome.is_ok() {
            confirm_over(&mut joiner_write).await.unwrap();
        }
        welcome
    };
    let inviter = async {
        let request: JoinRequest = frames::read_frame(&mut inviter_read).await.unwrap();
        answer(
            request,
            KEYING,
            "0042",
            peer(),
            &mut inviter_write,
            &mut inviter_read,
            invites,
            std::future::pending::<()>(),
        )
        .await
    };
    tokio::join!(joiner, inviter)
}

#[tokio::test]
async fn an_approved_device_receives_the_account_key_once() {
    let invites = Invites::default();
    let host = TestHost::new(true);
    let invite = invites.open(host.clone(), Instant::now());
    let code = code_for(&invite);
    let (joined, served) = pair(&invites, &code, KEYING).await;
    let welcome = joined.unwrap();
    served.unwrap();
    assert_eq!(welcome.device_index, 42);
    assert_eq!(host.outcomes(), [Ok(())]);
    assert!(!invites.is_open(Instant::now()));

    let (again, _) = pair(&invites, &code, KEYING).await;
    assert_eq!(again.unwrap_err(), JoinError::Refused(Refusal::NoInvite));
}

#[tokio::test]
async fn a_refused_approval_sends_nothing_and_closes_the_invitation() {
    let invites = Invites::default();
    let host = TestHost::new(false);
    let code = code_for(&invites.open(host.clone(), Instant::now()));
    let (joined, served) = pair(&invites, &code, KEYING).await;
    assert_eq!(joined.unwrap_err(), JoinError::Refused(Refusal::Declined));
    assert!(served.is_err());
    assert_eq!(host.outcomes(), [Err(Refusal::Declined)]);
    assert!(!invites.is_open(Instant::now()));
}

#[tokio::test]
async fn an_expired_code_is_refused() {
    let invites = Invites::default();
    let host = TestHost::new(true);
    let opened = Instant::now()
        .checked_sub(INVITE_LIFETIME + std::time::Duration::from_secs(1))
        .expect("the clock has run longer than one invitation");
    let code = code_for(&invites.open(host.clone(), opened));
    let (joined, _) = pair(&invites, &code, KEYING).await;
    assert_eq!(joined.unwrap_err(), JoinError::Refused(Refusal::Expired));
    assert!(host.outcomes().is_empty());
}

#[tokio::test]
async fn a_secret_is_accepted_once() {
    let invites = Invites::default();
    let invite = invites.open(TestHost::new(true), Instant::now());
    let proof = proof(&invite.secret, &invite.id, &KEYING);
    assert!(invites
        .claim(&invite.id, &proof, &KEYING, Instant::now())
        .is_ok());
    assert_eq!(
        invites
            .claim(&invite.id, &proof, &KEYING, Instant::now())
            .err(),
        Some(Refusal::AlreadyUsed)
    );
}

#[tokio::test]
async fn a_wrong_secret_or_another_connection_s_proof_is_refused_and_the_code_stays_open() {
    let invites = Invites::default();
    let host = TestHost::new(true);
    let invite = invites.open(host.clone(), Instant::now());
    let mut wrong = code_for(&invite);
    wrong.secret[0] ^= 1;
    let (joined, _) = pair(&invites, &wrong, KEYING).await;
    assert_eq!(joined.unwrap_err(), JoinError::Refused(Refusal::BadProof));

    let replayed = code_for(&invite);
    let (joined, _) = pair(&invites, &replayed, [8; 32]).await;
    assert_eq!(joined.unwrap_err(), JoinError::Refused(Refusal::BadProof));
    assert!(invites.is_open(Instant::now()));

    let (joined, _) = pair(&invites, &replayed, KEYING).await;
    assert!(joined.is_ok());
}

#[test]
fn the_check_is_four_digits_of_the_exported_material() {
    assert_eq!(check_digits(&[0, 0, 0, 0, 0, 0, 0, 7]), "0007");
    assert_eq!(check_digits(&[0, 0, 0, 0, 0, 1, 0x86, 0xa1]), "0001");
}
