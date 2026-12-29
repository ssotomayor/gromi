use crate::{
    bot_command_form as form,
    protocol::{BotCommand, ClientMessage, Id, OptionKind},
    state::{AppState, GatewayTx},
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const SETUP: &str = "Configurá Lechear en el perfil de CheleBot para este canal.";
const INVALID: &str = "No se pudo verificar el marcador. No se enviaron leches.";
const CHANGED: &str = "Cambió la cuenta, el canal o la configuración. No se enviaron leches.";
const SCHEMA: &str = "El comando Lechear no coincide con el formulario de Call of Duty.";
const DUP: &str = "Este marcador ya fue procesado. Comprobá el ranking antes de repetirlo.";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Config {
    bot: String,
    agent: String,
    aliases: BTreeMap<String, String>,
    names: BTreeMap<String, String>,
    channel: Option<Id>,
}
#[derive(Deserialize)]
struct Response {
    forja_damage_v1: Report,
}
#[derive(Deserialize)]
struct Report {
    players: Vec<Row>,
    total: u32,
}
#[derive(Deserialize)]
struct Row {
    name: String,
    damage: u32,
}

pub(super) fn requested(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    matches!(lower.as_str(), "@forjita lecheá" | "@forjita lechea")
}

fn location(owner: &str, guild: Id) -> PathBuf {
    let key = blake3::hash(format!("{owner}/{guild}").as_bytes());
    crate::identity::config_dir().join(format!("lechear-{key}.json"))
}
fn scope(s: &AppState, guild: Id) -> Option<PathBuf> {
    Some(location(&s.self_user.as_ref()?.pubkey, guild))
}
pub(crate) fn context(owner: &str, guild: Id, agent: &str) -> BTreeMap<String, String> {
    let Some(cfg) = load(&location(owner, guild)).filter(|c| c.agent == agent) else {
        return BTreeMap::new();
    };
    cfg.aliases
        .into_iter()
        .filter_map(|(alias, key)| Some((alias, cfg.names.get(&key)?.clone())))
        .collect()
}
pub(crate) fn annotate(text: &str, aliases: &BTreeMap<String, String>) -> String {
    text.lines()
        .map(|line| {
            if let Some((name, stats)) = line.split_once(" · ")
                && let Some(person) = aliases.get(&name.trim().to_lowercase())
            {
                return format!("{name} ({person}) · {stats}");
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn load(path: &Path) -> Option<Config> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn agent(s: &AppState, guild: Id) -> Option<String> {
    let mut found = s
        .members
        .iter()
        .filter(|m| m.guild_id == guild && m.user.username.eq_ignore_ascii_case("Forjita"));
    let one = found.next()?;
    (one.bot && found.next().is_none()).then(|| one.user.pubkey.clone())
}

fn command(s: &AppState, guild: Id, bot: &str) -> Option<BotCommand> {
    let mut all = form::visible_commands(s, guild, bot)
        .into_iter()
        .filter(|c| c.label.eq_ignore_ascii_case("Lechear"));
    let cmd = all.next()?;
    all.next().is_none().then_some(cmd)
}

fn plan(
    cmd: &BotCommand,
    guild: Id,
    channel: Id,
    cfg: &Config,
    keys: Vec<String>,
) -> Result<ClientMessage, &'static str> {
    let mut values = HashMap::new();
    for o in &cmd.options {
        if o.required
            && o.label.eq_ignore_ascii_case("Juego")
            && let OptionKind::Choice { choices } = &o.kind
        {
            for c in choices
                .iter()
                .filter(|c| c.label.eq_ignore_ascii_case("Call of Duty"))
            {
                if !values.is_empty() {
                    return Err(SCHEMA);
                }
                values.insert(o.id.clone(), c.value.clone());
            }
        }
    }
    if values.len() != 1 || keys.is_empty() || keys.len() > 7 {
        return Err(SCHEMA);
    }
    let mut picked = HashMap::new();
    for o in form::shown_options(cmd, &values) {
        let label = o.label.to_lowercase().replace('é', "e");
        if o.required
            && matches!(o.kind, OptionKind::Members { .. })
            && label.trim_matches(['¿', '?', ' ']) == "a quien lechear"
        {
            if !picked.is_empty() {
                return Err(SCHEMA);
            }
            picked.insert(o.id.clone(), keys.clone());
        }
    }
    let args = form::build_args(cmd, &values, &picked).map_err(|_| SCHEMA)?;
    if picked.len() != 1 || args.len() != 2 {
        return Err(SCHEMA);
    }
    Ok(ClientMessage::InvokeCommand {
        guild_id: guild,
        channel_id: channel,
        bot_pubkey: cfg.bot.clone(),
        command: cmd.id.clone(),
        args,
        parent: None,
    })
}

fn targets(bytes: &[u8], cfg: &Config) -> Result<(Vec<String>, Vec<u32>), &'static str> {
    let report = serde_json::from_slice::<Response>(bytes)
        .map_err(|_| INVALID)?
        .forja_damage_v1;
    let mut names = HashSet::new();
    let mut keys = Vec::new();
    let mut damage = Vec::new();
    if !(1..=8).contains(&report.players.len()) {
        return Err(INVALID);
    }
    for row in report.players {
        let name = row.name.trim().to_lowercase();
        if name.is_empty()
            || name.len() > 320
            || name.contains(['?', '@', '|', '�'])
            || name.chars().any(char::is_control)
            || !names.insert(name.clone())
        {
            return Err(INVALID);
        }
        damage.push(row.damage);
        if row.damage < 2000 {
            let key = cfg
                .aliases
                .get(&name)
                .ok_or("Falta vincular un alias exacto en CheleBot. No se enviaron leches.")?;
            if keys.contains(key) {
                return Err(INVALID);
            }
            keys.push(key.clone());
        }
    }
    if damage.iter().map(|v| u64::from(*v)).sum::<u64>() != u64::from(report.total) {
        return Err(INVALID);
    }
    if keys.is_empty() {
        return Err("Nadie hizo menos de 2.000 de daño.");
    }
    keys.sort();
    damage.sort();
    Ok((keys, damage))
}

fn claim(path: &Path) -> Result<(), &'static str> {
    use std::fs::OpenOptions;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map(|_| ())
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                DUP
            } else {
                "No se pudo guardar el registro local. No se enviaron leches."
            }
        })
}

fn ready(
    s: &AppState,
    guild: Id,
    channel: Id,
    path: &Path,
    cfg: &Config,
) -> Result<BotCommand, &'static str> {
    if scope(s, guild).as_deref() != Some(path)
        || s.selected_guild != Some(guild)
        || form::selected_text_channel(s, guild).map(|p| p.0) != Some(channel)
        || !crate::chat_view::server_takes_messages(s)
        || agent(s, guild).as_ref() != Some(&cfg.agent)
        || !form::online(s, guild, &cfg.agent)
        || !form::online(s, guild, &cfg.bot)
        || load(path).as_ref() != Some(cfg)
    {
        return Err(CHANGED);
    }
    command(s, guild, &cfg.bot).ok_or(SCHEMA)
}

pub(super) struct Job {
    guild: Id,
    channel: Id,
    path: PathBuf,
    cfg: Config,
    cmd: BotCommand,
    image: String,
}
pub(super) fn prepare(
    s: &AppState,
    channel: Id,
    text: &str,
    image: &str,
) -> Result<Job, &'static str> {
    if !requested(text) {
        return Err(SETUP);
    }
    let guild = s.selected_guild.ok_or(SETUP)?;
    let path = scope(s, guild).ok_or(SETUP)?;
    let cfg = load(&path).ok_or(SETUP)?;
    if cfg.channel != Some(channel) {
        return Err(SETUP);
    }
    let cmd = ready(s, guild, channel, &path, &cfg)?;
    Ok(Job {
        guild,
        channel,
        path,
        cfg,
        cmd,
        image: image.to_owned(),
    })
}

async fn run(job: Job, state: Signal<AppState>, gateway: GatewayTx) -> Result<usize, &'static str> {
    let Job {
        guild,
        channel,
        path,
        cfg,
        cmd,
        image,
    } = job;
    let raw = crate::agents::provider::damage(image)
        .await
        .map_err(|_| "Necesitás Forja con visión activa para lechear.")?;
    let (keys, damage) = targets(&raw, &cfg)?;
    let s = state.peek();
    if ready(&s, guild, channel, &path, &cfg)? != cmd {
        return Err(CHANGED);
    }
    if !keys.iter().all(|key| {
        s.members
            .iter()
            .any(|m| m.guild_id == guild && !m.bot && m.user.pubkey == *key)
    }) {
        return Err("Uno de los jugadores ya no está en la comunidad.");
    }
    let count = keys.len();
    let msg = plan(&cmd, guild, channel, &cfg, keys)?;
    // Reserve before enqueueing. Reconnection cannot tell us whether the bot applied a command.
    let game = blake3::hash(format!("{guild}/{}/{damage:?}", cfg.bot).as_bytes());
    enqueue(
        &gateway,
        &path.with_file_name(format!("lechear-{game}.sent")),
        msg,
    )?;
    Ok(count)
}

fn enqueue(gateway: &GatewayTx, path: &Path, msg: ClientMessage) -> Result<(), &'static str> {
    claim(path)?;
    gateway
        .0
        .send(msg)
        .map_err(|_| "Se perdió la conexión. Revisá el ranking antes de reintentar.")
}

pub(super) fn start(
    mut state: Signal<AppState>,
    gateway: GatewayTx,
    job: Result<Job, &'static str>,
) {
    spawn(async move {
        let result = match job {
            Ok(job) => run(job, state, gateway).await,
            Err(reason) => Err(reason),
        };
        state.write().error_toast = Some(match result {
            Ok(n) => format!("Lechear enviado a CheleBot para {n} jugador(es)."),
            Err(reason) => reason.to_string(),
        });
    });
}

#[component]
pub(super) fn Settings(bot: String, guild: Id, channel: Id) -> Element {
    let state = crate::state::use_app_state();
    let s = state.read();
    let path = scope(&s, guild).unwrap_or_default();
    let agent_key = agent(&s, guild).unwrap_or_default();
    let mut open = use_signal(|| false);
    let mut saved = use_signal(|| load(&path).filter(|c| c.bot == bot && c.agent == agent_key));
    let mut aliases = use_signal(|| saved.peek().clone().map(|c| c.aliases).unwrap_or_default());
    let mut member = use_signal(String::new);
    let mut alias = use_signal(String::new);
    let mut status = use_signal(String::new);
    if path.as_os_str().is_empty() || agent_key.is_empty() {
        return rsx! {};
    }
    let enabled = saved
        .read()
        .as_ref()
        .is_some_and(|c| c.channel == Some(channel));
    let people = if open() {
        form::people(&s, guild)
    } else {
        vec![]
    };
    let tag = crate::identity::discriminator(&agent_key).to_owned();
    let links = aliases
        .read()
        .iter()
        .map(|(a, k)| {
            (
                a.clone(),
                s.display_name(k),
                crate::identity::discriminator(k).to_owned(),
            )
        })
        .collect::<Vec<_>>();
    let mut save = move |active: bool| {
        let links = aliases();
        let s = state.peek();
        if scope(&s, guild).as_ref() != Some(&path) || agent(&s, guild).as_ref() != Some(&agent_key)
        {
            status.set(CHANGED.into());
            return;
        }
        let names = links
            .values()
            .filter_map(|key| {
                let member = s
                    .members
                    .iter()
                    .find(|m| m.guild_id == guild && !m.bot && m.user.pubkey == *key)?;
                let name = member.user.username.replace(['@', '\n', '\r'], "");
                Some((
                    key.clone(),
                    format!("{} #{}", name, crate::identity::discriminator(key)),
                ))
            })
            .collect::<BTreeMap<_, _>>();
        if links.values().any(|k| !names.contains_key(k)) {
            status.set("Eliminá los vínculos de quienes dejaron la comunidad.".into());
            return;
        }
        let c = Config {
            bot: bot.clone(),
            agent: agent_key.clone(),
            aliases: links,
            names,
            channel: active.then_some(channel),
        };
        if let Ok(data) = serde_json::to_string(&c)
            && crate::identity::write_private(&path, &data).is_ok()
        {
            saved.set(Some(c));
            status.set(
                if active {
                    "Activo solo en este canal."
                } else {
                    "Contexto guardado. Lecheo desactivado."
                }
                .into(),
            );
        } else {
            status.set("No se pudo guardar.".into())
        }
    };
    let mut context_only = save.clone();
    rsx! {
        div { class:"text-xs flex flex-col gap-2",
            button {class:"dxf-btn-quiet", onclick:move |_|open.toggle(),
                if enabled {"Lecheo automático · activo"} else {"Configurar lecheo automático"}
            }
            if open(){
                div {class:"flex flex-col gap-2 overflow-y-auto max-h-60 p-2",
                    p {"Al enviar @Forjita lecheá con una captura en este canal, tu cuenta enviará +1 por cada jugador con menos de 2.000 de daño. Requiere Forja con visión. Forjita #{tag}."}
                    p {"Los vínculos son contexto para Forjita en esta comunidad si se ejecuta en esta cuenta. Solo un canal puede tener lecheo automático."}
                    for (a,name,id) in links {
                        button {class:"text-left",onclick:move |_|{aliases.write().remove(&a);status.set("Guardá para aplicar los cambios.".into());}, "{a} → {name} #{id} ×"}
                    }
                    select { class:"bg-[var(--panel-solid)]",value:"{member}",onchange:move |e|member.set(e.value()),
                        option {value:"","Elegir miembro"}
                        for p in people {
                            option {value:p.pubkey.clone(),"{p.name} #{crate::identity::discriminator(&p.pubkey)}"}
                        }
                    }
                    input {class:"bg-[var(--panel-solid)] p-2",maxlength:"80",placeholder:"Nombre exacto con tag, por ejemplo [ABC] Uno",value:"{alias}",oninput:move|e|alias.set(e.value())}
                    button {class:"dxf-btn-quiet",onclick:move |_|{
                        let a=alias().trim().to_lowercase();
                        if a.is_empty()||member().is_empty()||aliases.read().contains_key(&a){status.set("Elegí un miembro y un alias sin vincular.".into());return}
                        aliases.write().insert(a,member());alias.set(String::new());member.set(String::new());status.set("Guardá para aplicar los cambios.".into());
                    },"Vincular alias"}
                    button {class:"dxf-cta",disabled:aliases.read().is_empty(),onclick:move |_|save(true),"Guardar y activar en este canal"}
                    button {class:"dxf-btn-quiet",onclick:move |_|context_only(false),"Guardar contexto y desactivar lecheo"}
                    p {"{status}"}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ArgValue, CommandOption};

    fn fixture() -> (BotCommand, Config) {
        let cmd = BotCommand::new("real_id", "Lechear")
            .option(CommandOption::choice(
                "j",
                "Juego",
                &[("s", "Smash"), ("w", "Call of Duty")],
            ))
            .option(CommandOption::members("p", "A quien lechear?", 1, 7))
            .option(
                CommandOption::integer("n", "Cantidad de jugadores", 1, 8).shown_when("j", &["s"]),
            )
            .option(CommandOption::members("extra", "Pacifistas", 1, 5).optional())
            .option(CommandOption::members("winners", "Ganadores", 1, 5).optional())
            .option(CommandOption::integer("kills", "Kills totales del equipo", 1, 999).optional());
        let cfg = Config {
            bot: "c".repeat(64),
            agent: "d".repeat(64),
            channel: Some(Id::new_v4()),
            names: BTreeMap::new(),
            aliases: BTreeMap::from([
                ("uno".into(), "a".repeat(64)),
                ("dos".into(), "b".repeat(64)),
            ]),
        };
        (cmd, cfg)
    }
    #[test]
    fn exact_message_only() {
        assert!(requested(" @Forjita lecheá "));
        assert!(requested("@FORJITA lechea"));
        for text in [
            "@Forjita no lecheá",
            "lecheá",
            "@Otro lecheá",
            "@Forjita lecheá a todos",
            "@Forjita lecheá\n@otro",
        ] {
            assert!(!requested(text))
        }
    }
    #[test]
    fn strict_boundary_and_unknowns() {
        let (_, mut cfg) = fixture();
        let raw=br#"{"forja_damage_v1":{"players":[{"name":"Uno","damage":1999},{"name":"Otro","damage":2000}],"total":3999}}"#;
        assert_eq!(targets(raw, &cfg).unwrap().0, vec!["a".repeat(64)]);
        for bad in [
            r#"{"choices":[]}"#,
            r#"{"forja_damage_v1":{"players":[{"name":"Uno","damage":1}],"total":2}}"#,
            r#"{"forja_damage_v1":{"players":[{"name":"Uno","damage":1},{"name":"Uno","damage":1}],"total":2}}"#,
        ] {
            assert!(targets(bad.as_bytes(), &cfg).is_err())
        }
        cfg.aliases.clear();
        assert!(targets(raw, &cfg).is_err());
    }
    #[test]
    fn aliases_stay_on_exact_rows() {
        let map = BTreeMap::from([("uno".into(), "Jugador #1234".into())]);
        assert_eq!(
            annotate("Uno · 100 de daño\nUno2 · 150 de daño", &map),
            "Uno (Jugador #1234) · 100 de daño\nUno2 · 150 de daño"
        );
        assert_ne!(location("a", Id::nil()), location("b", Id::nil()));
    }
    #[test]
    fn local_gateway_only() {
        let (mut cmd, mut cfg) = fixture();
        let bytes = if let Some(file) = std::env::var_os("FORJA_DAMAGE_FIXTURE") {
            let raw = std::fs::read(file).unwrap();
            let report = serde_json::from_slice::<Response>(&raw)
                .unwrap()
                .forja_damage_v1;
            assert_eq!(report.total, 12367);
            assert_eq!(
                report.players.iter().map(|r| r.damage).collect::<Vec<_>>(),
                [6197, 1962, 2572, 1636]
            );
            cfg.aliases = BTreeMap::from([
                (report.players[1].name.to_lowercase(), "a".repeat(64)),
                (report.players[3].name.to_lowercase(), "b".repeat(64)),
            ]);
            raw
        } else {
            br#"{"forja_damage_v1":{"players":[{"name":"uno","damage":1962},{"name":"dos","damage":1636}],"total":3598}}"#.to_vec()
        };
        let (keys, _) = targets(&bytes, &cfg).unwrap();
        let guild = Id::new_v4();
        let channel = cfg.channel.unwrap();
        let message = plan(&cmd, guild, channel, &cfg, keys.clone()).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mock = GatewayTx(tx);
        let path = std::env::temp_dir().join(format!("gromi-{}.sent", Id::new_v4()));
        enqueue(&mock, &path, message).unwrap();
        assert_eq!(
            enqueue(
                &mock,
                &path,
                plan(&cmd, guild, channel, &cfg, keys.clone()).unwrap()
            ),
            Err(DUP)
        );
        let ClientMessage::InvokeCommand {
            command,
            args,
            parent,
            bot_pubkey,
            channel_id,
            guild_id,
        } = rx.try_recv().unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (guild_id, channel_id, bot_pubkey, command, parent),
            (guild, channel, cfg.bot.clone(), "real_id".into(), None)
        );
        assert_eq!(args.len(), 2);
        assert_eq!(args[0].value, ArgValue::Choice("w".into()));
        assert_eq!(
            args[1].value,
            ArgValue::Members(vec!["a".repeat(64), "b".repeat(64)])
        );
        assert!(rx.try_recv().is_err());
        std::fs::remove_file(path).unwrap();
        cmd.options[1].label = "Pacifistas".into();
        assert!(plan(&cmd, guild, channel, &cfg, keys).is_err());
    }
}
