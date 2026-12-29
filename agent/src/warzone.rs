//! Agent-owned instructions. Only validated rows for the current guild enter a turn.
use gromi_protocol::{BotCommandSet, BotInstall, Id, Member, Permission};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) type Links = BTreeMap<String, String>;

fn directive(line: &str) -> bool {
    line.trim_start()
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("/warzone"))
}

pub(crate) fn instructions(text: &str) -> String {
    if !text.lines().any(directive) {
        return text.to_owned();
    }
    text.lines()
        .filter(|line| !directive(line))
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Default)]
pub(crate) struct Directory {
    bindings: HashMap<Id, Vec<(String, String)>>,
    members: HashMap<Id, HashMap<String, Person>>,
    commands: HashMap<String, Vec<(bool, Option<Permission>)>>,
    access: HashMap<Id, BotInstall>,
}

struct Person {
    handle: String,
    bot: bool,
    reads: Option<Vec<Id>>,
}

impl Directory {
    pub(crate) fn new(text: &str) -> Self {
        let mut dir = Self::default();
        for line in text.lines().filter(|l| directive(l)) {
            let mut parts = line.trim().split('|').map(str::trim);
            let (Some(head), Some(alias), Some(user), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let Ok(guild) = head[8..].trim().parse::<Id>() else {
                continue;
            };
            let Some(handle) = user.strip_prefix('@') else {
                continue;
            };
            if alias.is_empty()
                || alias.chars().count() > 80
                || alias.chars().any(char::is_control)
                || handle.is_empty()
            {
                continue;
            }
            dir.bindings
                .entry(guild)
                .or_default()
                .push((alias.into(), handle.to_lowercase()));
        }
        dir
    }

    pub(crate) fn update(&mut self, m: &Member) {
        let guild = m.guild_id;
        let name = &m.user.username;
        let key = &m.user.pubkey;
        self.remove(guild, key);
        let Some(tag) = key.get(key.len().saturating_sub(4)..) else {
            return;
        };
        let handle = format!("{name}#{tag}");
        if !(m.bot && name.eq_ignore_ascii_case("CheleBot"))
            && (m.bot
                || !self
                    .bindings
                    .get(&guild)
                    .is_some_and(|list| list.iter().any(|(_, u)| *u == handle.to_lowercase())))
        {
            return;
        }
        self.members.entry(guild).or_default().insert(
            key.clone(),
            Person {
                handle,
                bot: m.bot,
                reads: m.reads.clone(),
            },
        );
    }

    pub(crate) fn remove(&mut self, guild: Id, key: &str) {
        if let Some(people) = self.members.get_mut(&guild) {
            people.remove(key);
        }
    }

    pub(crate) fn leave(&mut self, guild: Id) {
        self.members.remove(&guild);
        self.access.remove(&guild);
    }

    pub(crate) fn links(&self, guild: Id) -> Links {
        let mut links = Links::new();
        let Some(rows) = self.bindings.get(&guild) else {
            return links;
        };
        let Some(people) = self.members.get(&guild) else {
            return links;
        };
        let mut seen = HashSet::new();
        for (alias, user) in rows {
            let normalized = alias.to_lowercase();
            if !seen.insert(normalized.clone()) {
                links.remove(&normalized);
                continue;
            }
            let mut matched = people
                .values()
                .filter(|p| !p.bot && p.handle.to_lowercase() == *user);
            if let Some(person) = matched.next()
                && matched.next().is_none()
            {
                links.insert(normalized, person.handle.clone());
            }
        }
        links
    }

    pub(crate) fn commands(&mut self, set: BotCommandSet) {
        let flags: Vec<_> = set
            .commands
            .into_iter()
            .filter(|c| {
                c.label.eq_ignore_ascii_case("Lechear") || c.id.eq_ignore_ascii_case("lechear")
            })
            .map(|c| (c.callable_by_apps, c.permission))
            .collect();
        if flags.is_empty() {
            self.commands.remove(&set.bot_pubkey);
        } else {
            self.commands.insert(set.bot_pubkey, flags);
        }
    }

    pub(crate) fn integrations(&mut self, guild: Id, me: &str, bots: Vec<BotInstall>) {
        self.access.remove(&guild);
        if let Some(own) = bots
            .into_iter()
            .find(|b| b.guild_id == guild && b.bot_pubkey == me)
        {
            self.access.insert(guild, own);
        }
    }

    pub(crate) fn status(&self, guild: Id, channel: Id) -> String {
        let mut bots = self
            .members
            .get(&guild)
            .into_iter()
            .flat_map(|m| m.iter())
            .filter(|(_, p)| p.bot);
        let (Some((key, bot)), None) = (bots.next(), bots.next()) else {
            return "No identifiqué un único CheleBot en esta comunidad.".into();
        };
        let Some([(callable, permission)]) = self.commands.get(key).map(Vec::as_slice) else {
            return "No encontré un único comando Lechear publicado por CheleBot.".into();
        };
        let command = if *callable {
            "CheleBot admite llamadas de agentes a Lechear."
        } else {
            "CheleBot no admite llamadas de agentes a Lechear."
        };
        let access = match self.access.get(&guild) {
            None => {
                "Permiso de la comunidad desconocido. Revisá Integraciones con un administrador."
            }
            Some(own) if !own.may_call.contains(key) => {
                "La comunidad no autorizó a este agente a llamar a CheleBot."
            }
            Some(own) if permission.is_some_and(|p| !own.has_permission(p)) => {
                "Al agente le falta el permiso del comando."
            }
            Some(own) if !own.access.reads(channel) => {
                "Este canal no está habilitado para el agente."
            }
            Some(_) => "La comunidad permite la llamada entre estas aplicaciones.",
        };
        let scope = if bot
            .reads
            .as_ref()
            .is_some_and(|ids| !ids.contains(&channel))
        {
            " CheleBot no tiene acceso a este canal."
        } else {
            ""
        };
        format!("{command} {access}{scope} Solo consulta. No se ejecutó el comando.")
    }
}

pub(crate) fn annotate(text: &str, links: &Links) -> String {
    text.lines()
        .map(|line| {
            if let Some((name, stats)) = line.split_once(" · ")
                && let Some(handle) = links.get(&name.trim().to_lowercase())
            {
                return format!("{name} ({handle}) · {stats}");
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use gromi_protocol::{BotCommand, User};

    fn member(guild_id: Id, name: &str, bot: bool) -> Member {
        Member {
            user: User {
                pubkey: "1234".repeat(16),
                username: name.into(),
            },
            guild_id,
            online: true,
            mobile: false,
            bot,
            roles: vec![],
            xp: 0,
            look: Default::default(),
            agent: None,
            reads: None,
        }
    }

    #[test]
    fn aliases_are_private_to_one_agent_and_guild() {
        let g = Id::new_v4();
        let h = Id::new_v4();
        let text =
            format!("Hola\r\n /Warzone {g} | [TAG] Player | @Ana#1234\r\n/warzone invalid\r\nFin");
        assert_eq!(instructions(&text), "Hola\nFin");
        let mut dir = Directory::new(&text);
        let mut other = Directory::default();
        let mut m = member(g, "Ana", false);
        dir.update(&m);
        other.update(&m);
        dir.update(&member(h, "Ana", false));
        assert!(other.links(g).is_empty());
        assert!(dir.links(h).is_empty());
        assert_eq!(
            annotate(
                "[TAG] Player · 1962 de daño\nOtro · 1636 de daño",
                &dir.links(g)
            ),
            "[TAG] Player (Ana#1234) · 1962 de daño\nOtro · 1636 de daño"
        );
        m.user.username = "Otra".into();
        dir.update(&m);
        assert!(dir.links(g).is_empty());
    }

    #[test]
    fn reject_collisions_bots_and_departed_members() {
        let g = Id::new_v4();
        let mut dir = Directory::new(&format!(
            "/warzone {g} | x | @Ana#1234\n/warzone {g} | X | @Ana#1234\n/warzone {g} | y | @Ana#1234"
        ));
        dir.update(&member(g, "Ana", true));
        assert!(dir.links(g).is_empty());
        let mut m = member(g, "Ana", false);
        dir.update(&m);
        assert_eq!(dir.links(g).len(), 1);
        m.user.pubkey = format!("{}1234", "f".repeat(60));
        dir.update(&m);
        assert!(dir.links(g).is_empty());
        dir.remove(g, &m.user.pubkey);
        assert_eq!(dir.links(g)["y"], "Ana#1234");
        dir.leave(g);
        assert!(dir.links(g).is_empty());
    }

    #[test]
    fn command_opt_in_and_guild_permission_are_independent() {
        let g = Id::new_v4();
        let channel = Id::new_v4();
        let mut dir = Directory::default();
        let m = member(g, "CheleBot", true);
        dir.update(&m);
        let key = m.user.pubkey;
        let cmd = BotCommand::new("lechear", "Lechear");
        dir.commands(BotCommandSet {
            bot_pubkey: key.clone(),
            commands: vec![cmd.clone()],
        });
        assert!(dir.status(g, channel).contains("no admite"));
        dir.commands(BotCommandSet {
            bot_pubkey: key.clone(),
            commands: vec![cmd.callable_by_apps()],
        });
        assert!(dir.status(g, channel).contains("desconocido"));
        let mut own = BotInstall {
            guild_id: g,
            bot_pubkey: "me".into(),
            name: "Agent".into(),
            permissions: vec![],
            intents: vec![],
            may_call: vec![],
            app: None,
            pending: None,
            look: Default::default(),
            access: Default::default(),
        };
        dir.integrations(g, "me", vec![own.clone()]);
        assert!(dir.status(g, channel).contains("no autorizó"));
        own.may_call.push(key);
        dir.integrations(g, "me", vec![own]);
        assert!(dir.status(g, channel).contains("permite la llamada"));
        dir.integrations(g, "me", vec![]);
        assert!(dir.status(g, channel).contains("desconocido"));
    }
}
