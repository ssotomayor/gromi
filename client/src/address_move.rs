//! Saved addresses naming the VPS by `discordia.world` move to `usegromi.xyz` as each
//! file loads, so the old names can be retired. Delete one release after it ships (#697).

use std::collections::BTreeMap;

use crate::session::SessionMode;

const MOVES: [(&str, &str); 3] = [
    ("rendezvous.discordia.world", "rendezvous.usegromi.xyz"),
    ("app.discordia.world", "app.usegromi.xyz"),
    ("push.discordia.world", "push.usegromi.xyz"),
];

fn new_host(host: &str) -> Option<&'static str> {
    MOVES
        .iter()
        .find(|(old, _)| host.eq_ignore_ascii_case(old))
        .map(|(_, new)| *new)
}

pub fn url(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    let host = new_host(&rest[..end])?;
    Some(format!("{scheme}://{host}{}", &rest[end..]))
}

pub fn origin(origin: &str) -> Option<String> {
    let (host, port) = origin.rsplit_once(':')?;
    Some(format!("{}:{port}", new_host(host)?))
}

pub fn mode(mode: &mut SessionMode) -> bool {
    let target = match mode {
        SessionMode::Remote { server_url } => Some(server_url),
        SessionMode::ByCode { rendezvous_url, .. } => Some(rendezvous_url),
        SessionMode::SelfHost { rendezvous_url, .. } => rendezvous_url.as_mut(),
    };
    match target.and_then(|old| url(old).map(|new| (old, new))) {
        Some((old, new)) => {
            *old = new;
            true
        }
        None => false,
    }
}

pub fn origin_keys<V>(map: &mut BTreeMap<String, V>) -> bool {
    let old: Vec<String> = map
        .keys()
        .filter(|key| origin(key).is_some())
        .cloned()
        .collect();
    for key in &old {
        if let (Some(value), Some(new)) = (map.remove(key), origin(key)) {
            map.entry(new).or_insert(value);
        }
    }
    !old.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_old_hosts_move_and_the_rest_of_the_address_stays() {
        assert_eq!(
            url("ws://rendezvous.discordia.world:7700").as_deref(),
            Some("ws://rendezvous.usegromi.xyz:7700")
        );
        assert_eq!(
            url("wss://App.Discordia.World/gateway").as_deref(),
            Some("wss://app.usegromi.xyz/gateway")
        );
        assert_eq!(
            url("https://push.discordia.world").as_deref(),
            Some("https://push.usegromi.xyz")
        );
        for kept in [
            "ws://rendezvous.usegromi.xyz:7700",
            "wss://discordia.world",
            "wss://chat.example.org",
            "quic://abc@1.2.3.4:9001",
            "not a url",
        ] {
            assert_eq!(url(kept), None, "{kept}");
        }
        assert_eq!(
            origin("app.discordia.world:443").as_deref(),
            Some("app.usegromi.xyz:443")
        );
        assert_eq!(origin("quic:abc"), None);
    }

    #[test]
    fn every_saved_mode_moves_its_address() {
        let mut remote = SessionMode::Remote {
            server_url: "wss://app.discordia.world".into(),
        };
        let mut by_code = SessionMode::ByCode {
            rendezvous_url: "ws://rendezvous.discordia.world:7700".into(),
            code: "purple-fox".into(),
        };
        assert!(mode(&mut remote) && mode(&mut by_code));
        assert_eq!(
            remote,
            SessionMode::Remote {
                server_url: "wss://app.usegromi.xyz".into()
            }
        );
        assert_eq!(
            by_code,
            SessionMode::ByCode {
                rendezvous_url: "ws://rendezvous.usegromi.xyz:7700".into(),
                code: "purple-fox".into(),
            }
        );
        assert!(!mode(&mut remote), "a second pass changes nothing");
    }

    #[test]
    fn each_saved_file_moves_once_on_load_and_keeps_its_servers() {
        let root = crate::identity::test_config_dir();
        let old_remote = SessionMode::Remote {
            server_url: "wss://app.discordia.world".into(),
        };
        let mut joined = crate::known_servers::KnownServer::new(old_remote.clone());
        joined.name = Some("Lantern".into());
        joined.origin = Some("app.discordia.world:443".into());
        crate::known_servers::save(&[
            joined,
            crate::known_servers::KnownServer::new(SessionMode::Remote {
                server_url: "wss://app.usegromi.xyz".into(),
            }),
        ]);
        let rail = crate::known_servers::load();
        assert_eq!(rail.len(), 1, "the old and new spelling are one server");
        assert_eq!(rail[0].name.as_deref(), Some("Lantern"));
        assert_eq!(rail[0].origin.as_deref(), Some("app.usegromi.xyz:443"));
        assert_eq!(crate::known_servers::load(), rail);

        crate::session::save(&crate::session::SavedSession {
            mode: old_remote,
            live: true,
        })
        .unwrap();
        let session = crate::session::load().unwrap().unwrap();
        assert!(session.live);
        assert_eq!(
            session.mode,
            SessionMode::Remote {
                server_url: "wss://app.usegromi.xyz".into()
            }
        );

        let owner = "11".repeat(32);
        let mut ledger = crate::xp_ledger::Ledger::default();
        ledger.record("app.discordia.world:443", 120);
        crate::xp_ledger::save(&owner, &ledger).unwrap();
        assert_eq!(
            crate::xp_ledger::load(&owner).by_server,
            BTreeMap::from([("app.usegromi.xyz:443".to_string(), 120)])
        );

        let push = r#"{"relay":"https://push.discordia.world","servers":{"app.discordia.world:443":{"handle":"h","key":"k"}}}"#;
        std::fs::write(root.join(crate::push::registration::STATE_FILE), push).unwrap();
        let state = crate::push::registration::PushState::load(&root);
        assert_eq!(state.relay.as_deref(), Some("https://push.usegromi.xyz"));
        assert_eq!(state.servers["app.usegromi.xyz:443"].handle, "h");
        for file in ["servers.json", "session.json", "push.json"] {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            assert!(!text.contains("discordia"), "{file} written back");
        }
    }

    #[test]
    fn an_entry_already_under_the_new_origin_is_kept() {
        let mut map = BTreeMap::from([
            ("app.discordia.world:443".to_string(), 1),
            ("rendezvous.discordia.world:7700".to_string(), 2),
            ("rendezvous.usegromi.xyz:7700".to_string(), 3),
            ("quic:abc".to_string(), 4),
        ]);
        assert!(origin_keys(&mut map));
        assert_eq!(
            map,
            BTreeMap::from([
                ("app.usegromi.xyz:443".to_string(), 1),
                ("rendezvous.usegromi.xyz:7700".to_string(), 3),
                ("quic:abc".to_string(), 4),
            ])
        );
        assert!(!origin_keys(&mut map));
    }
}
