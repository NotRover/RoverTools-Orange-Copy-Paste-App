import React, { useRef, useState } from "react";
import type { AppScreen, AppTheme } from "../../../types";
import { Button } from "../../../design/Button";
import { Block, RowInfo } from "../../../design/Rows";
import { useCardClickAction } from "../../../hooks/useCardClickAction";
import { useHotkeys } from "../../../hooks/useHotkeys";
import { ChevronRightIcon, PlayIcon } from "../../icons";
import { SectionList } from "../settings-screen/SettingsNav";
import { useSwitch } from "../settings-screen/settingReads";
// The two panes and the page heading are those of Settings.
import "../settings-screen/SettingsScreen.css";
import { Keys, topics, type Topic } from "./topics";
import "./GuideScreen.css";

/** What the app can do, one topic at a time: a few steps, each with a picture. */
const GuideScreen: React.FC<{
  theme: AppTheme;
  onNavigate: (screen: AppScreen) => void;
  /** Play the walkthrough video. */
  onWatch: () => void;
}> = ({ theme, onNavigate, onWatch }) => {
  const [popupKeys] = useSwitch("popup_keys");
  const all = topics(useHotkeys(), popupKeys, useCardClickAction());
  const [openId, setOpenId] = useState(all[0].id);
  const at = all.findIndex((t) => t.id === openId);
  const { id, title, lead, facts, steps, keys, more, screen } = all[at];
  const next: Topic | undefined = all[at + 1];

  const screenRef = useRef<HTMLDivElement>(null);
  const open = (topic: string) => {
    setOpenId(topic);
    screenRef.current?.scrollTo({ top: 0 });
  };

  return (
    <div className="settings-screen" ref={screenRef}>
      <div className="settings-layout guide-layout">
        <nav className="set-nav" aria-label="Guide">
          <SectionList sections={all} active={openId} onSelect={open} />
          <Button onClick={onWatch}>
            <PlayIcon />
            Watch the video
          </Button>
        </nav>

        <article key={id} className="set-section guide-topic">
          <header>
            <h2 className="set-section-name">{title}</h2>
            <p className="guide-lead">{lead}</p>
            <ul className="guide-facts">
              {facts.map((fact, i) => (
                <li key={i}>{fact}</li>
              ))}
            </ul>
          </header>

          <ol className="guide-steps">
            {steps.map((step, i) => (
              <li key={step.picture} className="guide-step">
                <img
                  src={`/guide/${step.picture}-${theme}.webp`}
                  width={640}
                  height={340}
                  alt=""
                  draggable={false}
                />
                <span className="guide-number">{i + 1}</span>
                <div className="guide-words">
                  <h3 className="ui-row-label">{step.title}</h3>
                  <p className="ui-row-desc">{step.text}</p>
                </div>
              </li>
            ))}
          </ol>

          {keys && (
            <Block title="Keys in this popup" small>
              {keys.map((line) => (
                <div key={line.does} className="guide-key-line">
                  {line.does}
                  <Keys keys={line.keys} />
                </div>
              ))}
            </Block>
          )}

          <Block title="More things you can do" small>
            {more.map((line) => (
              <div key={line.name} className="ui-row">
                <RowInfo label={line.name} desc={line.text} />
              </div>
            ))}
          </Block>

          <footer className="guide-foot">
            {screen && (
              <Button kind="primary" onClick={() => onNavigate(screen.id)}>
                Open {screen.name}
              </Button>
            )}
            {next && (
              <Button onClick={() => open(next.id)}>
                Next: {next.label}
                <ChevronRightIcon />
              </Button>
            )}
          </footer>
        </article>
      </div>
    </div>
  );
};

export default GuideScreen;
