use std::collections::BTreeMap;

use crate::config::Config;
use crate::desktop::Desktop;
use crate::effect::Effect;
use crate::event::Event;
use crate::geometry::{Edges, Rect, Scale};
use crate::layout::LayoutMode;
use crate::output::{Output, OutputId, Transform};
use crate::workspace::WorkspaceId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutputSpec {
    pub name: String,
    pub logical: Rect,
    #[serde(default)]
    pub scale: Scale,
    #[serde(default)]
    pub reserved: Edges,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowExpectation {
    #[serde(default)]
    pub rect: Option<Rect>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub floating: Option<bool>,
    #[serde(default)]
    pub workspace: Option<u32>,
    #[serde(default)]
    pub fullscreen: Option<bool>,
    #[serde(default)]
    pub minimized: Option<bool>,
    #[serde(default)]
    pub focused: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Expect {
    #[serde(default)]
    pub focus: Option<u64>,
    #[serde(default)]
    pub windows: BTreeMap<u64, WindowExpectation>,
    #[serde(default)]
    pub summaries: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub event: Event,
    #[serde(default)]
    pub expect: Option<Expect>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub config: Option<String>,
    pub outputs: Vec<OutputSpec>,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub id: u64,
    pub rect: Option<Rect>,
    pub floating: bool,
    pub visible: bool,
    pub workspace: u32,
    pub fullscreen: bool,
    pub maximized: bool,
    pub minimized: bool,
    pub sticky: bool,
    pub urgent: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub focus: Option<u64>,
    pub active: BTreeMap<u32, u32>,
    pub active_output: Option<u32>,
    pub layouts: BTreeMap<u32, LayoutMode>,
    pub windows: Vec<WindowSnapshot>,
    pub stacking: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub step: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub snapshots: Vec<Snapshot>,
    pub summaries: Vec<Vec<String>>,
    pub failures: Vec<Failure>,
}

pub fn load(text: &str) -> Result<Trace, serde_json::Error> {
    serde_json::from_str(text)
}

pub fn replay(trace: &Trace) -> Report {
    let mut report = Report::default();
    let config = match trace.config.as_deref() {
        None => Config::default(),
        Some(text) => match Config::parse(text) {
            Ok(config) => config,
            Err(diagnostics) => {
                report.failures.push(Failure {
                    step: "config".to_string(),
                    detail: format!("{diagnostics:?}"),
                });
                Config::default()
            }
        },
    };
    let outputs: Vec<Output> = trace
        .outputs
        .iter()
        .enumerate()
        .map(|(index, spec)| Output {
            id: OutputId(index as u32),
            name: spec.name.clone(),
            logical: spec.logical,
            scale: spec.scale,
            reserved: spec.reserved,
            transform: Transform::Normal,
            primary: spec.primary,
        })
        .collect();
    let (mut desktop, first) = Desktop::new(config, outputs);
    report.summaries.push(summarize(&first));
    for step in &trace.steps {
        let effects = desktop.apply(step.event.clone());
        let snapshot = desktop.snapshot();
        let summaries = summarize(&effects);
        if let Some(expect) = &step.expect {
            check(
                expect,
                &snapshot,
                &summaries,
                &step.name,
                &mut report.failures,
            );
        }
        report.snapshots.push(snapshot);
        report.summaries.push(summaries);
    }
    report
}

fn summarize(effects: &[Effect]) -> Vec<String> {
    effects.iter().map(Effect::summary).collect()
}

fn check(
    expect: &Expect,
    snapshot: &Snapshot,
    summaries: &[String],
    step: &str,
    failures: &mut Vec<Failure>,
) {
    let mut fail = |detail: String| {
        failures.push(Failure {
            step: step.to_string(),
            detail,
        })
    };
    if expect.focus.is_some() && expect.focus != snapshot.focus {
        fail(format!(
            "focus expected {:?} but found {:?}",
            expect.focus, snapshot.focus
        ));
    }
    for (id, wanted) in &expect.windows {
        let Some(found) = snapshot.windows.iter().find(|window| window.id == *id) else {
            fail(format!("window {id} expected but missing"));
            continue;
        };
        if wanted.rect.is_some() && wanted.rect != found.rect {
            fail(format!(
                "window {id} rect expected {:?} but found {:?}",
                wanted.rect, found.rect
            ));
        }
        if wanted
            .visible
            .is_some_and(|visible| visible != found.visible)
        {
            fail(format!(
                "window {id} visibility expected {:?} but found {}",
                wanted.visible, found.visible
            ));
        }
        if wanted
            .floating
            .is_some_and(|floating| floating != found.floating)
        {
            fail(format!(
                "window {id} floating expected {:?} but found {}",
                wanted.floating, found.floating
            ));
        }
        if wanted
            .workspace
            .is_some_and(|workspace| workspace != found.workspace)
        {
            fail(format!(
                "window {id} workspace expected {:?} but found {}",
                wanted.workspace, found.workspace
            ));
        }
        if wanted
            .fullscreen
            .is_some_and(|value| value != found.fullscreen)
        {
            fail(format!(
                "window {id} fullscreen expected {:?} but found {}",
                wanted.fullscreen, found.fullscreen
            ));
        }
        if wanted
            .minimized
            .is_some_and(|value| value != found.minimized)
        {
            fail(format!(
                "window {id} minimized expected {:?} but found {}",
                wanted.minimized, found.minimized
            ));
        }
        if wanted
            .focused
            .is_some_and(|value| value != (snapshot.focus == Some(*id)))
        {
            fail(format!("window {id} focused expected {:?}", wanted.focused));
        }
    }
    if !expect.summaries.is_empty() && expect.summaries != summaries {
        fail(format!(
            "effects expected {:?} but found {:?}",
            expect.summaries, summaries
        ));
    }
}

pub fn workspace_number(desktop: &Desktop, id: WorkspaceId) -> Option<u32> {
    desktop
        .workspaces()
        .iter()
        .find(|workspace| workspace.id == id)
        .map(|workspace| workspace.number)
}
