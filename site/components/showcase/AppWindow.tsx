import type React from "react";
import {
  CalendarBlank,
  CaretDown,
  CaretRight,
  CaretUp,
  ChatCircle,
  Crown,
  DotsThreeVertical,
  Gif,
  HardDrives,
  Headphones,
  LockKey,
  MagnifyingGlass,
  Microphone,
  Monitor,
  Plus,
  Smiley,
  SpeakerHigh,
  Sticker,
  TextT,
  Users,
} from "@phosphor-icons/react/ssr";
import {
  CHANNELS,
  DIVIDER,
  GUILD,
  HERO_LABEL,
  HERO_MESSAGES,
  HERO_TYPING,
  ME,
  ME_CARD,
  MEMBER_GROUPS,
  OFFLINE,
  PEOPLE,
  RAIL,
  TOPIC,
} from "@/lib/showcase";
import Avatar from "./Avatar";
import Badge from "./Badge";
import Banner from "./Banner";
import { MessageView, Typing } from "./MessageView";

function TitleBar() {
  return (
    <div className="win-bar">
      <div className="win-lights">
        <span />
        <span />
        <span />
        <img src="/gromi-mark-on-dark.svg" alt="" width={22} height={24} />
      </div>
      <div className="win-title">{GUILD.name}</div>
    </div>
  );
}

export function Rail() {
  return (
    <div className="rail">
      <span className="rail-grip" />
      <div className="rail-list">
        <div className="rail-item">
          <span className="rail-tile">
            <ChatCircle size={21} />
            <span className="rail-count">{RAIL.unreadDms}</span>
          </span>
          <span className="rail-label">Messages</span>
        </div>
        <div className="rail-server">
          <span className="rail-host">
            <HardDrives size={21} />
            <span className="rail-dot" />
          </span>
          <span className="rail-toggle">
            <CaretDown size={12} />
            {RAIL.guilds.length}
          </span>
          {RAIL.guilds.map((g) => (
            <span
              key={g.name}
              className={`rail-guild${g.active ? " rail-guild-active" : ""}${g.unread ? " rail-guild-unread" : ""}`}
              style={{ backgroundColor: g.tile }}
            >
              {g.emoji}
            </span>
          ))}
          <span className="rail-tile rail-dashed">
            <Plus size={19} />
          </span>
        </div>
        <div className="rail-server rail-server-other">
          <span className="rail-host">
            <HardDrives size={21} />
            <span className="rail-dot" />
          </span>
          <span className="rail-toggle">
            <CaretRight size={12} />
            {RAIL.otherServer.guilds}
          </span>
        </div>
        <span className="rail-tile rail-dashed rail-add">
          <HardDrives size={21} />
        </span>
      </div>
    </div>
  );
}

export function ChannelList() {
  return (
    <div className="channels">
      <Banner height={96} fade />
      <div className="channels-head">
        <span>{GUILD.name}</span>
        <CaretDown size={14} />
      </div>
      <div className="channels-list">
        {CHANNELS.map((c) => (
          <div key={c.category}>
            <div className="channels-cat">{c.category}</div>
            {c.channels.map((ch) => (
              <div key={ch.name}>
                <div className={`channel${ch.active ? " channel-active" : ""}${ch.unread ? " channel-unread" : ""}`}>
                  {ch.kind === "text" ? (
                    <span className="channel-hash">#</span>
                  ) : (
                    <span className="channel-icon">
                      <SpeakerHigh size={16} />
                    </span>
                  )}
                  <span className="channel-name">{ch.name}</span>
                  {ch.locked ? (
                    <span className="channel-icon">
                      <LockKey size={14} />
                    </span>
                  ) : null}
                </div>
                {ch.inside?.map((who) => (
                  <div key={who} className="channel-voice">
                    <Avatar who={who} size={20} />
                    <span className="channel-name">{PEOPLE[who].name}</span>
                  </div>
                ))}
              </div>
            ))}
          </div>
        ))}
      </div>
      <div className="me">
        <Avatar who={ME} size={32} status ring="var(--panel)" />
        <div className="me-text">
          <span className="me-name">
            {PEOPLE[ME].name} <span>{ME_CARD.role}</span>
          </span>
          <span className="me-key">{ME_CARD.npubShort}</span>
          <span className="me-xp" style={{ "--fill": `${ME_CARD.xp}%` } as React.CSSProperties} />
        </div>
        <span className="me-more">
          <CaretUp size={14} />
        </span>
        <span className="tool">
          <Microphone size={17} />
        </span>
        <span className="tool">
          <Headphones size={17} />
        </span>
      </div>
    </div>
  );
}

export function ChatColumn({ compact }: { compact?: boolean }) {
  return (
    <div className="chat">
      <div className="chat-head">
        <span className="chat-hash">#</span>
        <span className="chat-name">{TOPIC.channel}</span>
        <span className="chat-topic">{TOPIC.topic}</span>
        {compact ? null : (
          <>
            <span className="chat-events">
              <CalendarBlank size={15} />
              Events
              <span className="chat-events-count">{TOPIC.events}</span>
            </span>
            <span className="chat-search">
              <MagnifyingGlass size={15} />
              Search
            </span>
            <span className="tool">
              <DotsThreeVertical size={19} weight="bold" />
            </span>
          </>
        )}
        <span className="tool tool-on">
          <Users size={17} />
        </span>
      </div>
      <div className="chat-log">
        <div className="chat-divider">
          <span />
          {DIVIDER}
          <span />
        </div>
        {HERO_MESSAGES.map((m) => (
          <MessageView key={`${m.who}${m.at}`} m={m} />
        ))}
        <Typing text={HERO_TYPING.text} />
      </div>
      <div className="composer-wrap">
        <div className="composer">
          <span className="tool">
            <Plus size={16} />
          </span>
          <span className="composer-hint">Message #{TOPIC.channel}</span>
          {compact ? null : (
            <span className="tool">
              <TextT size={16} />
            </span>
          )}
          <span className="tool">
            <Smiley size={17} />
          </span>
          <span className="tool">
            <Gif size={17} />
          </span>
          {compact ? null : (
            <span className="tool">
              <Sticker size={17} />
            </span>
          )}
        </div>
        {compact ? null : (
          <div className="composer-keys">
            <span>
              <b>Enter</b> to send
            </span>
            <span>
              <b>Shift+Enter</b> new line
            </span>
            <span>
              <b>:name</b> for emoji
            </span>
          </div>
        )}
      </div>
    </div>
  );
}

export function MemberList() {
  const count = MEMBER_GROUPS.reduce((n, g) => n + g.members.length, 0);
  return (
    <div className="members">
      <div className="members-head">
        <span>Members</span>
        <span>{count}</span>
      </div>
      {MEMBER_GROUPS.map((g) => (
        <div key={g.role}>
          <div className="members-cat">
            {g.emoji ? <span>{g.emoji}</span> : null}
            {g.role} — {g.members.length}
          </div>
          {g.members.map(({ who, owner, host }) => {
            const p = PEOPLE[who];
            return (
              <div key={who} className="member">
                <Avatar who={who} size={28} status ring="var(--panel)" />
                <span className="member-name" style={{ color: p.color }}>
                  {p.name}
                </span>
                {owner ? <Crown size={13} weight="fill" className="member-badge" /> : null}
                {host ? <Monitor size={13} className="member-badge" /> : null}
                {p.kind ? <Badge kind={p.kind} /> : null}
              </div>
            );
          })}
        </div>
      ))}
      <div className="members-cat">
        <span>▸</span>
        Offline — {OFFLINE}
      </div>
    </div>
  );
}

/** The whole app as a picture; `compact` is the phone's chat column alone. */
export default function AppWindow({ compact }: { compact?: boolean }) {
  if (compact) {
    return (
      <div className="phone" role="img" aria-label={HERO_LABEL}>
        <ChatColumn compact />
      </div>
    );
  }
  return (
    <div className="win" role="img" aria-label={HERO_LABEL}>
      <TitleBar />
      <div className="win-body">
        <Rail />
        <ChannelList />
        <ChatColumn />
        <MemberList />
      </div>
    </div>
  );
}
