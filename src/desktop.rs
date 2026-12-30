use std::collections::{BTreeMap, BTreeSet};

use crate::bindings::{Action, Direction, Scratch};
use crate::config::Config;
use crate::effect::{App, ConfigOutcome, Effect, SessionCommand, ShellCommand};
use crate::event::{Anchor, Drag, DragKind, Event, Phase, Request};
use crate::geometry::{Pos, Rect, Size};
use crate::layout::{LayoutMode, LayoutParams, tile};
use crate::output::{Output, OutputId};
use crate::protocol::{BindingInfo, OutputInfo, WindowInfo, WorkspaceInfo};
use crate::trace::{Snapshot, WindowSnapshot};
use crate::window::{Flags, Window, WindowId, WindowSpec};
use crate::workspace::{Workspace, WorkspaceId};

pub const MAX_WINDOWS: usize = 4096;
pub const MAX_WORKSPACES: u32 = 256;
pub const MOVE_STEP: i32 = 32;
pub const RESIZE_STEP: i32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focus {
    pub output: Option<OutputId>,
    pub workspace: Option<WorkspaceId>,
    pub window: Option<WindowId>,
}

#[derive(Default)]
struct Queue {
    effects: Vec<Effect>,
    configure: BTreeMap<WindowId, Rect>,
    state: BTreeMap<WindowId, Flags>,
    visibility: BTreeMap<WindowId, bool>,
    raise: Vec<WindowId>,
    focus: Option<Option<WindowId>>,
}

#[derive(Clone, Copy)]
struct DragState {
    window: WindowId,
    kind: DragKind,
    origin: Rect,
    pointer: Pos,
}

pub struct Desktop {
    config: Config,
    previous: Option<Config>,
    outputs: Vec<Output>,
    workspaces: Vec<Workspace>,
    windows: BTreeMap<WindowId, Window>,
    active: BTreeMap<OutputId, WorkspaceId>,
    active_output: Option<OutputId>,
    focus: Option<WindowId>,
    history: Vec<WindowId>,
    scratch: Option<WorkspaceId>,
    drag: Option<DragState>,
    next_workspace: u32,
}

impl Desktop {
    pub fn new(config: Config, outputs: Vec<Output>) -> (Desktop, Vec<Effect>) {
        let per_output = config.workspaces.per_output;
        let initial = config.workspaces.initial;
        let preferred = outputs
            .iter()
            .find(|output| output.primary)
            .or_else(|| outputs.first())
            .map(|output| output.id);
        let mut desktop = Desktop {
            config,
            previous: None,
            outputs: Vec::new(),
            workspaces: Vec::new(),
            windows: BTreeMap::new(),
            active: BTreeMap::new(),
            active_output: preferred,
            focus: None,
            history: Vec::new(),
            scratch: None,
            drag: None,
            next_workspace: 1,
        };
        let mut queue = Queue::default();
        if !per_output {
            let ids: Vec<WorkspaceId> = (1..=initial)
                .map(|number| desktop.create_workspace(number, None))
                .collect();
            for id in ids {
                desktop.relayout_workspace(id, true, &mut queue);
            }
        }
        for output in outputs {
            desktop.add_output(output, &mut queue);
        }
        (desktop, queue.effects)
    }

    pub fn apply(&mut self, event: Event) -> Vec<Effect> {
        let mut queue = Queue::default();
        self.handle(event, &mut queue);
        if self
            .focus
            .is_some_and(|window| !self.is_window_visible(window))
        {
            let next = self
                .active_output
                .and_then(|output| self.active.get(&output).copied())
                .and_then(|workspace| self.pick_focus(workspace));
            self.set_focus(next, &mut queue);
        }
        flush(queue)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn outputs(&self) -> &[Output] {
        &self.outputs
    }

    pub fn output(&self, id: OutputId) -> Option<&Output> {
        self.outputs.iter().find(|output| output.id == id)
    }

    pub fn workspaces(&self) -> &[Workspace] {
        &self.workspaces
    }

    pub fn workspace(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.workspaces.iter().find(|workspace| workspace.id == id)
    }

    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.windows.values()
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.get(&id)
    }

    pub fn active_output(&self) -> Option<OutputId> {
        self.active_output
    }

    pub fn active_workspace(&self, output: OutputId) -> Option<WorkspaceId> {
        self.active.get(&output).copied()
    }

    pub fn history(&self) -> &[WindowId] {
        &self.history
    }

    pub fn focus(&self) -> Focus {
        let workspace = self
            .focus
            .and_then(|window| self.windows.get(&window))
            .map(|window| window.workspace);
        Focus {
            output: self.active_output,
            workspace,
            window: self.focus,
        }
    }

    pub fn is_workspace_visible(&self, workspace: WorkspaceId) -> bool {
        self.active.values().any(|active| *active == workspace)
    }

    pub fn is_window_visible(&self, window: WindowId) -> bool {
        self.windows.get(&window).is_some_and(|found| {
            !found.flags.minimized
                && (if found.flags.sticky {
                    self.workspace_output(found.workspace).is_some()
                } else {
                    self.is_workspace_visible(found.workspace)
                })
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            focus: self.focus.map(|id| id.0),
            active: self
                .active
                .iter()
                .map(|(output, workspace)| (output.0, workspace.0))
                .collect(),
            active_output: self.active_output.map(|output| output.0),
            layouts: self
                .workspaces
                .iter()
                .map(|workspace| (workspace.id.0, workspace.layout))
                .collect(),
            windows: self
                .windows
                .values()
                .map(|window| WindowSnapshot {
                    id: window.id.0,
                    rect: window.configured,
                    floating: window.floating.is_some(),
                    visible: window.visible,
                    workspace: window.workspace.0,
                    fullscreen: window.flags.fullscreen,
                    maximized: window.flags.maximized,
                    minimized: window.flags.minimized,
                    sticky: window.flags.sticky,
                    urgent: window.flags.urgent,
                })
                .collect(),
            stacking: self
                .workspaces
                .iter()
                .flat_map(|workspace| workspace.floats.iter())
                .map(|id| id.0)
                .collect(),
        }
    }

    pub fn windows_info(&self) -> Vec<WindowInfo> {
        self.windows
            .values()
            .map(|window| WindowInfo {
                id: window.id.0,
                app: window.app.clone(),
                instance: window.instance.clone(),
                title: window.title.clone(),
                kind: window.kind,
                workspace: window.workspace.0,
                output: window.output.map(|output| output.0),
                floating: window.floating.is_some(),
                rect: window.configured,
                fullscreen: window.flags.fullscreen,
                maximized: window.flags.maximized,
                minimized: window.flags.minimized,
                sticky: window.flags.sticky,
                urgent: window.flags.urgent,
                focused: self.focus == Some(window.id),
                visible: window.visible,
            })
            .collect()
    }

    pub fn workspaces_info(&self) -> Vec<WorkspaceInfo> {
        self.workspaces
            .iter()
            .map(|workspace| WorkspaceInfo {
                id: workspace.id.0,
                number: workspace.number,
                name: workspace.name.clone(),
                output: workspace.output.map(|output| output.0),
                layout: workspace.layout,
                visible: self.is_workspace_visible(workspace.id),
                windows: workspace.len(),
            })
            .collect()
    }

    pub fn outputs_info(&self) -> Vec<OutputInfo> {
        self.outputs
            .iter()
            .map(|output| OutputInfo {
                id: output.id.0,
                name: output.name.clone(),
                logical: output.logical,
                scale: output.scale,
                reserved: output.reserved,
                primary: output.primary,
                workspace: self.active.get(&output.id).map(|workspace| workspace.0),
                active: self.active_output == Some(output.id),
            })
            .collect()
    }

    pub fn bindings_info(&self) -> Vec<BindingInfo> {
        self.config
            .bindings
            .iter()
            .map(|(chord, action)| BindingInfo {
                chord: chord.to_string(),
                action: action.id(),
            })
            .collect()
    }

    pub fn focus_id(&self) -> Option<u64> {
        self.focus.map(|id| id.0)
    }

    pub fn config_text(&self) -> String {
        self.config.to_toml()
    }

    fn workspace_mut(&mut self, id: WorkspaceId) -> Option<&mut Workspace> {
        self.workspaces
            .iter_mut()
            .find(|workspace| workspace.id == id)
    }

    fn output_by_name(&self, name: &str) -> Option<OutputId> {
        self.outputs
            .iter()
            .find(|output| output.name == name)
            .map(|output| output.id)
    }

    fn workspace_output(&self, workspace: WorkspaceId) -> Option<OutputId> {
        if let Some(owner) = self
            .workspace(workspace)
            .and_then(|found| found.output)
            .filter(|owner| self.output(*owner).is_some())
        {
            return Some(owner);
        }
        self.active
            .iter()
            .find(|(_, active)| **active == workspace)
            .map(|(output, _)| *output)
    }

    fn work_area(&self, workspace: WorkspaceId) -> Rect {
        self.workspace_output(workspace)
            .and_then(|output| self.output(output))
            .map_or_else(Rect::default, |found| found.work_area())
    }

    fn full_area(&self, workspace: WorkspaceId) -> Rect {
        self.workspace_output(workspace)
            .and_then(|output| self.output(output))
            .map_or_else(Rect::default, |found| found.logical)
    }

    fn current_workspace(&self) -> Option<WorkspaceId> {
        self.focus
            .and_then(|id| self.windows.get(&id))
            .map(|found| found.workspace)
            .or_else(|| {
                self.active_output
                    .and_then(|output| self.active.get(&output).copied())
            })
    }

    fn workspace_numbers(&self) -> Vec<u32> {
        let per_output = self.config.workspaces.per_output;
        let mut numbers: Vec<u32> = self
            .workspaces
            .iter()
            .filter(|workspace| {
                Some(workspace.id) != self.scratch
                    && (!per_output || workspace.output == self.active_output)
            })
            .map(|workspace| workspace.number)
            .collect();
        numbers.sort_unstable();
        numbers.dedup();
        numbers
    }

    fn handle(&mut self, event: Event, queue: &mut Queue) {
        match event {
            Event::OutputAdded(output) => self.add_output(output, queue),
            Event::OutputRemoved(output) => self.remove_output(output, queue),
            Event::OutputResized { output, logical } => self.resize_output(output, logical, queue),
            Event::OutputScale { output, scale } => {
                if let Some(found) = self.outputs.iter_mut().find(|found| found.id == output) {
                    found.scale = scale;
                }
            }
            Event::OutputReserved { output, reserved } => {
                if let Some(found) = self.outputs.iter_mut().find(|found| found.id == output) {
                    found.reserved = reserved;
                }
                self.relayout_output(Some(output), queue);
            }
            Event::OutputPrimary(output) => {
                for found in &mut self.outputs {
                    found.primary = found.id == output;
                }
            }
            Event::WorkspaceSelect { workspace } => self.select_workspace(workspace, queue),
            Event::WindowAdded(spec) => self.add_window(spec, queue),
            Event::WindowRemoved(window) => self.remove_window(window, queue),
            Event::WindowTitle { window, title } => {
                if let Some(found) = self.windows.get_mut(&window) {
                    found.title = title;
                }
            }
            Event::WindowMinSize { window, min } => self.set_min_size(window, min, queue),
            Event::WindowFloating { window, rect } => self.settle_floating(window, rect, queue),
            Event::WindowUrgent { window } => self.set_urgent(window, queue),
            Event::WindowRequest { window, request } => self.request(window, request, queue),
            Event::Drag(drag) => self.drag(drag, queue),
            Event::Key(chord) => {
                if let Some(action) = self.config.bindings.get(chord) {
                    self.run_action(action, queue);
                }
            }
            Event::Action(action) => self.run_action(action, queue),
            Event::ConfigCandidate(text) => self.candidate(text, queue),
            Event::ConfigRollback => self.rollback(queue),
            Event::ConfigReset => self.reset(queue),
        }
    }

    fn add_output(&mut self, output: Output, queue: &mut Queue) {
        if self.outputs.iter().any(|found| found.id == output.id) {
            return;
        }
        let id = output.id;
        let name = output.name.clone();
        self.outputs.push(output);
        if self.active_output.is_none() {
            self.active_output = Some(id);
        }
        let mut moved: Vec<WorkspaceId> = Vec::new();
        if self.config.workspaces.per_output {
            for number in 1..=self.config.workspaces.initial {
                let workspace = self.create_workspace(number, Some(id));
                if let Some(found) = self.workspace_mut(workspace) {
                    found.preferred = Some(name.clone());
                }
                self.relayout_workspace(workspace, true, queue);
            }
        } else {
            for workspace in &mut self.workspaces {
                if workspace.preferred.as_deref() == Some(name.as_str()) {
                    workspace.output = None;
                    moved.push(workspace.id);
                }
            }
            if let Some(first) = moved.first()
                && let Some(found) = self.workspace_mut(*first)
            {
                found.output = Some(id);
            }
        }
        let target = if self.config.workspaces.per_output {
            self.workspaces
                .iter()
                .find(|workspace| workspace.output == Some(id))
                .map(|workspace| workspace.id)
        } else if let Some(first) = moved.first() {
            Some(*first)
        } else {
            let hidden = self
                .workspaces
                .iter()
                .find(|workspace| {
                    Some(workspace.id) != self.scratch
                        && !self.is_workspace_visible(workspace.id)
                        && workspace
                            .output
                            .is_none_or(|owner| self.output(owner).is_none())
                })
                .map(|workspace| workspace.id);
            Some(
                hidden.unwrap_or_else(|| self.create_workspace(self.next_workspace_number(), None)),
            )
        };
        if let Some(target) = target {
            self.active.insert(id, target);
            queue.effects.push(Effect::Workspace {
                output: id,
                workspace: target,
            });
        }
        self.relayout_output(Some(id), queue);
        self.refresh_visibility(queue);
    }

    fn remove_output(&mut self, id: OutputId, queue: &mut Queue) {
        let Some(index) = self.outputs.iter().position(|found| found.id == id) else {
            return;
        };
        let dragging_here = self.drag.is_some_and(|state| {
            self.windows
                .get(&state.window)
                .and_then(|window| window.output)
                == Some(id)
        });
        if dragging_here {
            self.drag = None;
        }
        let removed = self.outputs.remove(index);
        let displaced = self.active.remove(&id);
        let fallback = self
            .outputs
            .get(index)
            .or_else(|| self.outputs.last())
            .map(|found| found.id);
        if let Some(fallback) = fallback {
            if self.config.workspaces.per_output {
                let sources: Vec<WorkspaceId> = self
                    .workspaces
                    .iter()
                    .filter(|workspace| workspace.output == Some(id))
                    .map(|workspace| workspace.id)
                    .collect();
                for source in sources {
                    let number = self
                        .workspace(source)
                        .map_or(1, |workspace| workspace.number);
                    let target = self.create_workspace(number, Some(fallback));
                    self.move_workspace_windows(source, target);
                    self.workspaces.retain(|workspace| workspace.id != source);
                }
                let target = self
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.output == Some(fallback))
                    .map(|workspace| workspace.id);
                if let Some(target) = target.filter(|_| !self.active.contains_key(&fallback)) {
                    self.active.insert(fallback, target);
                    queue.effects.push(Effect::Workspace {
                        output: fallback,
                        workspace: target,
                    });
                }
            } else {
                for found in &mut self.workspaces {
                    if found.output == Some(id) {
                        found.output = Some(fallback);
                        found.preferred = Some(removed.name.clone());
                    }
                }
                if let Some(source) = displaced {
                    self.active.insert(fallback, source);
                    queue.effects.push(Effect::Workspace {
                        output: fallback,
                        workspace: source,
                    });
                }
            }
            if self.active_output == Some(id) {
                self.active_output = Some(fallback);
                queue.effects.push(Effect::OutputFocus(fallback));
            }
        } else {
            self.active_output = None;
        }
        self.relayout_output(fallback, queue);
        self.refresh_visibility(queue);
        if self
            .focus
            .is_some_and(|window| !self.is_window_visible(window))
        {
            let next = self
                .active_output
                .and_then(|output| self.active.get(&output).copied())
                .and_then(|workspace| self.pick_focus(workspace));
            self.set_focus(next, queue);
        }
    }

    fn resize_output(&mut self, id: OutputId, logical: Rect, queue: &mut Queue) {
        if let Some(found) = self.outputs.iter_mut().find(|found| found.id == id) {
            found.logical = logical;
        } else {
            return;
        }
        self.relayout_output(Some(id), queue);
    }

    fn relayout_output(&mut self, output: Option<OutputId>, queue: &mut Queue) {
        let Some(output) = output else {
            return;
        };
        let targets: Vec<WorkspaceId> = self
            .workspaces
            .iter()
            .map(|workspace| workspace.id)
            .filter(|workspace| self.workspace_output(*workspace) == Some(output))
            .collect();
        for workspace in targets {
            self.relayout_workspace(workspace, true, queue);
        }
    }

    fn create_workspace(&mut self, number: u32, output: Option<OutputId>) -> WorkspaceId {
        let id = WorkspaceId(self.next_workspace);
        self.next_workspace += 1;
        let scratch = number == 0;
        let name = self
            .config
            .workspaces
            .names
            .get(usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX))
            .cloned()
            .unwrap_or_else(|| number.to_string());
        let preferred = output
            .and_then(|owner| self.output(owner))
            .map(|found| found.name.clone());
        self.workspaces.push(Workspace {
            id,
            number,
            name,
            output,
            preferred,
            layout: if scratch {
                LayoutMode::Floating
            } else {
                self.config.desktop.layout
            },
            previous: None,
            tiles: Vec::new(),
            floats: Vec::new(),
            focused: None,
            dynamic: !scratch
                && self.config.workspaces.dynamic
                && number > self.config.workspaces.initial,
        });
        id
    }

    fn next_workspace_number(&self) -> u32 {
        self.workspaces
            .iter()
            .filter(|workspace| Some(workspace.id) != self.scratch)
            .map(|workspace| workspace.number)
            .max()
            .unwrap_or(0)
            + 1
    }

    fn workspace_for_number(&self, number: u32, output: Option<OutputId>) -> Option<WorkspaceId> {
        self.workspaces
            .iter()
            .filter(|workspace| Some(workspace.id) != self.scratch && workspace.number == number)
            .find(|workspace| !self.config.workspaces.per_output || workspace.output == output)
            .map(|workspace| workspace.id)
    }

    fn ensure_workspace(
        &mut self,
        number: u32,
        output: Option<OutputId>,
        create: bool,
    ) -> Option<WorkspaceId> {
        if let Some(found) = self.workspace_for_number(number, output) {
            return Some(found);
        }
        if !create || number == 0 || self.workspaces.len() >= MAX_WORKSPACES as usize {
            return None;
        }
        Some(self.create_workspace(number, output))
    }

    fn scratch_workspace(&mut self) -> Option<WorkspaceId> {
        if let Some(found) = self.scratch {
            return Some(found);
        }
        if self.workspaces.len() >= MAX_WORKSPACES as usize {
            return None;
        }
        let id = self.create_workspace(0, None);
        self.scratch = Some(id);
        Some(id)
    }

    fn prune_workspace(&mut self, id: WorkspaceId) {
        let prunable = self
            .workspace(id)
            .is_some_and(|found| found.dynamic && found.is_empty())
            && Some(id) != self.scratch
            && !self.is_workspace_visible(id);
        if prunable {
            self.workspaces.retain(|workspace| workspace.id != id);
        }
    }

    fn select_workspace(&mut self, target: WorkspaceId, queue: &mut Queue) {
        let Some(found) = self.workspace(target) else {
            return;
        };
        let owner = found
            .output
            .or(self.active_output)
            .or_else(|| self.outputs.first().map(|output| output.id));
        let Some(output) = owner.filter(|id| self.output(*id).is_some()) else {
            return;
        };
        if self.config.workspaces.per_output && found.output != Some(output) {
            return;
        }
        let Some(current) = self.active.get(&output).copied() else {
            return;
        };
        if current == target {
            self.focus_output(output, queue);
            return;
        }
        let remembered = self.focus.filter(|window| {
            self.windows
                .get(window)
                .is_some_and(|found| found.workspace == current)
        });
        if let Some(found) = self.workspace_mut(current) {
            found.focused = remembered;
        }
        let displaced: Vec<OutputId> = self
            .active
            .iter()
            .filter(|(owner, active)| **active == target && **owner != output)
            .map(|(owner, _)| *owner)
            .collect();
        self.active.insert(output, target);
        queue.effects.push(Effect::Workspace {
            output,
            workspace: target,
        });
        for owner in displaced {
            let replacement = self.replacement_workspace(owner);
            self.active.insert(owner, replacement);
            queue.effects.push(Effect::Workspace {
                output: owner,
                workspace: replacement,
            });
            self.relayout_workspace(replacement, true, queue);
        }
        self.relayout_workspace(target, false, queue);
        self.refresh_visibility(queue);
        self.focus_output(output, queue);
    }

    fn replacement_workspace(&mut self, owner: OutputId) -> WorkspaceId {
        let hidden = self
            .workspaces
            .iter()
            .find(|workspace| {
                Some(workspace.id) != self.scratch
                    && !self.is_workspace_visible(workspace.id)
                    && workspace
                        .output
                        .is_none_or(|assigned| assigned == owner || self.output(assigned).is_none())
            })
            .map(|workspace| workspace.id);
        hidden.unwrap_or_else(|| self.create_workspace(self.next_workspace_number(), None))
    }

    fn select_number(&mut self, number: u32, queue: &mut Queue) {
        let target =
            self.ensure_workspace(number, self.active_output, self.config.workspaces.dynamic);
        if let Some(target) = target {
            self.select_workspace(target, queue);
        }
    }

    fn step_workspace(&mut self, forward: bool, queue: &mut Queue) {
        let Some(current) = self.current_workspace() else {
            return;
        };
        let numbers = self.workspace_numbers();
        let current_number = self
            .workspace(current)
            .map_or(1, |workspace| workspace.number);
        let Some(index) = numbers.iter().position(|number| *number == current_number) else {
            return;
        };
        let target = if forward {
            match numbers.get(index + 1) {
                Some(number) => Some(*number),
                None if self.config.workspaces.dynamic => {
                    Some(numbers.last().copied().unwrap_or(0) + 1)
                }
                None => None,
            }
        } else if index > 0 {
            Some(numbers[index - 1])
        } else {
            None
        };
        if let Some(number) = target {
            self.select_number(number, queue);
        }
    }

    fn focus_output(&mut self, output: OutputId, queue: &mut Queue) {
        if self.output(output).is_none() {
            return;
        }
        if self.active_output != Some(output) {
            self.active_output = Some(output);
            queue.effects.push(Effect::OutputFocus(output));
        }
        let next = self
            .active
            .get(&output)
            .copied()
            .and_then(|workspace| self.pick_focus(workspace));
        self.set_focus(next, queue);
    }

    fn cycle_output(&mut self, forward: bool, queue: &mut Queue) {
        let count = self.outputs.len();
        if count < 2 {
            return;
        }
        let current = self
            .active_output
            .and_then(|id| self.outputs.iter().position(|output| output.id == id))
            .unwrap_or(0);
        let next = if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        };
        if let Some(output) = self.outputs.get(next) {
            let id = output.id;
            self.focus_output(id, queue);
        }
    }

    fn floating_rect(&self, remembered: Option<Rect>, min: Size, area: Rect) -> Rect {
        let wanted = remembered.map_or(Size::new(area.w * 3 / 5, area.h * 3 / 5), |rect| {
            rect.size()
        });
        let size = wanted.at_least(min).at_most(area.size());
        remembered
            .unwrap_or_else(|| area.centered_in(size))
            .with_size(size)
            .fit_inside(area)
    }

    fn add_window(&mut self, spec: WindowSpec, queue: &mut Queue) {
        if self.windows.len() >= MAX_WINDOWS || self.windows.contains_key(&spec.id) {
            return;
        }
        let id = spec.id;
        let rule = self
            .config
            .first_rule(&spec.app, &spec.instance, &spec.title, spec.kind)
            .cloned();
        let parent = spec
            .transient
            .filter(|parent| self.windows.contains_key(parent));
        let active_output = self
            .active_output
            .filter(|output| self.output(*output).is_some());
        let workspace = if let Some(number) = rule.as_ref().and_then(|rule| rule.workspace) {
            let owner = rule
                .as_ref()
                .and_then(|rule| rule.output.as_deref())
                .and_then(|name| self.output_by_name(name))
                .or(active_output);
            self.ensure_workspace(number, owner, true)
        } else if let Some(parent) = parent {
            self.windows.get(&parent).map(|found| found.workspace)
        } else {
            let offered = spec.floating.and_then(|rect| {
                let center = rect.center();
                self.outputs
                    .iter()
                    .find(|output| output.logical.contains(center))
                    .map(|output| output.id)
            });
            let owner = offered.or(active_output);
            owner
                .and_then(|output| self.active.get(&output).copied())
                .or_else(|| self.workspaces.first().map(|workspace| workspace.id))
        };
        let Some(workspace) = workspace else {
            return;
        };
        let area = self.work_area(workspace);
        let layout = self
            .workspace(workspace)
            .map_or(LayoutMode::Hybrid, |found| found.layout);
        let dialog = parent.is_some() || spec.kind.is_dialog();
        let floating = spec
            .tiled
            .map(|tiled| !tiled)
            .or(rule.as_ref().and_then(|rule| rule.floating))
            .unwrap_or_else(|| !layout.tiles() || (layout == LayoutMode::Hybrid && dialog));
        let mut window = Window::from_spec(spec);
        window.workspace = workspace;
        window.output = self.workspace_output(workspace);
        let offered = window.floating.or(window.remembered);
        window.floating = None;
        window.remembered = offered;
        if floating {
            let rect = self.floating_rect(offered, window.min, area);
            window.floating = Some(rect);
            window.remembered = Some(rect);
        }
        if rule.as_ref().and_then(|rule| rule.sticky) == Some(true) {
            window.flags.sticky = true;
        }
        let focus_wanted = rule
            .as_ref()
            .and_then(|rule| rule.focus)
            .unwrap_or(self.config.focus.new_windows);
        let index = window.tiled_index;
        self.windows.insert(id, window);
        if let Some(found) = self.workspace_mut(workspace) {
            if floating {
                found.floats.push(id);
            } else if index.is_some_and(|index| index <= found.tiles.len()) {
                found.tiles.insert(index.unwrap_or(0), id);
            } else {
                found.tiles.push(id);
            }
        }
        self.relayout_workspace(workspace, false, queue);
        self.refresh_visibility(queue);
        if self.is_workspace_visible(workspace) {
            if focus_wanted {
                self.set_focus(Some(id), queue);
            }
        } else if let Some(found) = self.windows.get_mut(&id).filter(|_| focus_wanted) {
            found.flags.urgent = true;
            queue.state.insert(id, found.flags);
        }
    }

    fn remove_window(&mut self, id: WindowId, queue: &mut Queue) {
        let Some(window) = self.windows.remove(&id) else {
            return;
        };
        let workspace = window.workspace;
        let was_focused = self.focus == Some(id);
        self.history.retain(|found| *found != id);
        for found in self.windows.values_mut() {
            if found.transient == Some(id) {
                found.transient = None;
            }
        }
        if let Some(found) = self.workspace_mut(workspace) {
            found.tiles.retain(|found| *found != id);
            found.floats.retain(|found| *found != id);
            if found.focused == Some(id) {
                found.focused = None;
            }
        }
        if was_focused {
            let next = self.pick_focus(workspace);
            self.set_focus(next, queue);
        }
        self.relayout_workspace(workspace, false, queue);
        self.refresh_visibility(queue);
        self.prune_workspace(workspace);
    }

    fn move_window(&mut self, id: WindowId, target: WorkspaceId, focus: bool, queue: &mut Queue) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let source = window.workspace;
        if source == target {
            return;
        }
        let floating = window.floating.is_some();
        let index = self
            .workspace(source)
            .and_then(|found| found.tiles.iter().position(|found| *found == id));
        let output = self.workspace_output(target);
        let was_focused = self.focus == Some(id);
        let floating = floating
            || self
                .workspace(target)
                .is_some_and(|found| found.layout == LayoutMode::Floating);
        let offered = (!window.floating.is_some() && floating)
            .then(|| self.floating_rect(window.remembered, window.min, self.work_area(target)));
        if let Some(found) = self.windows.get_mut(&id) {
            found.workspace = target;
            found.output = output;
            found.tiled_index = index;
            if let Some(rect) = offered {
                found.floating = Some(rect);
                found.remembered = Some(rect);
            }
        }
        if let Some(found) = self.workspace_mut(source) {
            found.tiles.retain(|found| *found != id);
            found.floats.retain(|found| *found != id);
            if found.focused == Some(id) {
                found.focused = None;
            }
        }
        if let Some(found) = self.workspace_mut(target) {
            if floating {
                found.floats.push(id);
            } else {
                found.tiles.push(id);
            }
        }
        self.relayout_workspace(source, false, queue);
        self.relayout_workspace(target, false, queue);
        self.refresh_visibility(queue);
        if focus && self.is_window_visible(id) {
            self.set_focus(Some(id), queue);
        } else if was_focused {
            let next = self.pick_focus(source);
            self.set_focus(next, queue);
        }
        self.prune_workspace(source);
    }

    fn move_workspace_windows(&mut self, source: WorkspaceId, target: WorkspaceId) {
        if source == target {
            return;
        }
        let Some(found) = self.workspace(source) else {
            return;
        };
        let tiles = found.tiles.clone();
        let floats = found.floats.clone();
        let focused = found.focused;
        let output = self.workspace_output(target);
        for id in tiles.iter().chain(floats.iter()) {
            if let Some(window) = self.windows.get_mut(id) {
                window.workspace = target;
                window.output = output;
            }
        }
        if let Some(found) = self.workspace_mut(target) {
            found.tiles.extend(tiles);
            found.floats.extend(floats);
            if found.focused.is_none() {
                found.focused = focused;
            }
        }
    }

    fn toggle_floating(&mut self, id: WindowId, queue: &mut Queue) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let workspace = window.workspace;
        let floating = window.floating;
        let remembered = window.remembered;
        let min = window.min;
        let index = window.tiled_index;
        let area = self.work_area(workspace);
        let position = self
            .workspace(workspace)
            .and_then(|found| found.tiles.iter().position(|found| *found == id));
        let rect = self.floating_rect(remembered, min, area);
        if floating.is_some() {
            if let Some(found) = self.workspace_mut(workspace) {
                let at = index.unwrap_or(found.tiles.len()).min(found.tiles.len());
                found.tiles.insert(at, id);
                found.floats.retain(|found| *found != id);
            }
            if let Some(found) = self.windows.get_mut(&id) {
                found.floating = None;
                found.pinned = Some(false);
            }
        } else {
            if let Some(found) = self.workspace_mut(workspace) {
                found.tiles.retain(|found| *found != id);
                found.floats.push(id);
            }
            if let Some(found) = self.windows.get_mut(&id) {
                found.floating = Some(rect);
                found.remembered = Some(rect);
                found.tiled_index = position;
                found.pinned = Some(true);
            }
        }
        self.relayout_workspace(workspace, false, queue);
        if floating.is_none() {
            queue.raise.push(id);
        }
        self.set_focus(Some(id), queue);
    }

    fn set_flag(&mut self, id: WindowId, apply: impl FnOnce(&mut Flags), queue: &mut Queue) {
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        apply(&mut window.flags);
        let flags = window.flags;
        let workspace = window.workspace;
        queue.state.insert(id, flags);
        self.relayout_workspace(workspace, false, queue);
        self.refresh_visibility(queue);
    }

    fn set_min_size(&mut self, id: WindowId, min: Size, queue: &mut Queue) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let workspace = window.workspace;
        let floating = window.floating;
        if let Some(found) = self.windows.get_mut(&id) {
            found.min = min;
        }
        if let Some(rect) = floating {
            let area = self.work_area(workspace);
            let settled = rect.with_size(rect.size().at_least(min)).fit_inside(area);
            self.settle_floating(id, settled, queue);
        }
    }

    fn settle_floating(&mut self, id: WindowId, rect: Rect, queue: &mut Queue) {
        if self
            .windows
            .get(&id)
            .is_none_or(|found| found.floating.is_none())
        {
            return;
        }
        let workspace = self.windows.get(&id).map(|found| found.workspace);
        let Some(output) = workspace.and_then(|workspace| self.workspace_output(workspace)) else {
            return;
        };
        let area = self.work_area(workspace.unwrap_or_default());
        let full = self.full_area(workspace.unwrap_or_default());
        if let Some(found) = self.windows.get_mut(&id) {
            found.floating = Some(rect);
            found.remembered = Some(rect);
        }
        self.place(id, rect, area, full, output, queue);
    }

    fn set_urgent(&mut self, id: WindowId, queue: &mut Queue) {
        self.set_flag(id, |flags| flags.urgent = true, queue);
        if self.config.focus.urgent && self.is_window_visible(id) {
            self.set_focus(Some(id), queue);
        }
    }

    fn minimize(&mut self, id: WindowId, queue: &mut Queue) {
        let workspace = self.windows.get(&id).map(|found| found.workspace);
        self.set_flag(id, |flags| flags.minimized = true, queue);
        if self.focus == Some(id) {
            let next = workspace.and_then(|workspace| self.pick_focus(workspace));
            self.set_focus(next, queue);
        }
    }

    fn request(&mut self, id: WindowId, request: Request, queue: &mut Queue) {
        if !self.windows.contains_key(&id) {
            return;
        }
        match request {
            Request::Close => queue.effects.push(Effect::Close { window: id }),
            Request::Fullscreen(value) => {
                self.set_flag(id, move |flags| flags.fullscreen = value, queue);
                self.focus_visible(id, queue);
            }
            Request::Maximize(value) => {
                self.set_flag(id, move |flags| flags.maximized = value, queue)
            }
            Request::Minimize => self.minimize(id, queue),
            Request::Restore => {
                self.set_flag(id, |flags| flags.minimized = false, queue);
                self.focus_visible(id, queue);
            }
            Request::Activate => {
                self.set_flag(id, |flags| flags.minimized = false, queue);
                let workspace = self.windows.get(&id).map(|found| found.workspace);
                if let Some(workspace) =
                    workspace.filter(|workspace| !self.is_workspace_visible(*workspace))
                {
                    self.select_workspace(workspace, queue);
                }
                self.focus_visible(id, queue);
            }
        }
    }

    fn focus_visible(&mut self, id: WindowId, queue: &mut Queue) {
        if self.is_window_visible(id) {
            self.set_focus(Some(id), queue);
        }
    }

    fn relayout_workspace(&mut self, id: WorkspaceId, fit: bool, queue: &mut Queue) {
        let Some(workspace) = self.workspaces.iter().find(|workspace| workspace.id == id) else {
            return;
        };
        let Some(output) = self.workspace_output(id) else {
            return;
        };
        let tiles = workspace.tiles.clone();
        let floats = workspace.floats.clone();
        let params = LayoutParams::new(
            workspace.layout,
            self.config.desktop.gaps,
            self.config.desktop.outer,
            self.config.desktop.master,
        );
        let Some(found) = self.output(output) else {
            return;
        };
        let area = found.work_area();
        let full = found.logical;
        let rects = tile(params, area, tiles.len());
        for (window, slot) in tiles.iter().zip(rects) {
            self.place(*window, slot, area, full, output, queue);
        }
        for window in floats {
            let Some(rect) = self.windows.get(&window).and_then(|found| found.floating) else {
                continue;
            };
            let settled = if fit || !rect.intersects(area) {
                rect.fit_inside(area)
            } else {
                rect
            };
            if let Some(found) = self.windows.get_mut(&window) {
                found.floating = Some(settled);
                found.remembered = Some(settled);
            }
            self.place(window, settled, area, full, output, queue);
        }
    }

    fn place(
        &mut self,
        window: WindowId,
        slot: Rect,
        area: Rect,
        full: Rect,
        output: OutputId,
        queue: &mut Queue,
    ) {
        let Some(found) = self.windows.get_mut(&window) else {
            return;
        };
        let target = if found.flags.fullscreen {
            full
        } else if found.flags.maximized {
            area
        } else {
            found.floating.unwrap_or(slot)
        };
        found.output = Some(output);
        if found.configured != Some(target) {
            found.configured = Some(target);
            queue.configure.insert(window, target);
        }
    }

    fn refresh_visibility(&mut self, queue: &mut Queue) {
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        for id in ids {
            let visible = self.is_window_visible(id);
            let output = self
                .windows
                .get(&id)
                .and_then(|found| self.workspace_output(found.workspace));
            if let Some(found) = self.windows.get_mut(&id) {
                found.output = output;
                if found.visible != visible {
                    found.visible = visible;
                    queue.visibility.insert(id, visible);
                }
            }
        }
    }

    fn set_focus(&mut self, target: Option<WindowId>, queue: &mut Queue) {
        if target.is_some_and(|window| !self.windows.contains_key(&window)) {
            return;
        }
        if self.focus == target {
            return;
        }
        if let Some(window) = target {
            self.history.retain(|found| *found != window);
            self.history.insert(0, window);
            let found = self.windows.get(&window);
            let workspace = found.map(|found| found.workspace);
            let floating = found.is_some_and(|found| found.floating.is_some());
            let urgent = found.is_some_and(|found| found.flags.urgent);
            if urgent && let Some(found) = self.windows.get_mut(&window) {
                found.flags.urgent = false;
                queue.state.insert(window, found.flags);
            }
            if let Some(found) = workspace.and_then(|workspace| self.workspace_mut(workspace)) {
                found.focused = Some(window);
                if floating {
                    found.floats.retain(|found| *found != window);
                    found.floats.push(window);
                    queue.raise.push(window);
                }
            }
        }
        self.focus = target;
        queue.focus = Some(target);
    }

    fn pick_focus(&self, workspace: WorkspaceId) -> Option<WindowId> {
        let candidate = |id: WindowId| {
            self.windows
                .get(&id)
                .is_some_and(|found| found.workspace == workspace && !found.flags.minimized)
                && self.is_window_visible(id)
        };
        let found = self.workspace(workspace);
        found
            .and_then(|found| found.focused)
            .filter(|id| candidate(*id))
            .or_else(|| self.history.iter().copied().find(|id| candidate(*id)))
            .or_else(|| {
                found.and_then(|found| {
                    found
                        .floats
                        .iter()
                        .rev()
                        .chain(found.tiles.iter().rev())
                        .copied()
                        .find(|id| candidate(*id))
                })
            })
    }

    fn neighbor(&self, from: WindowId, direction: Direction, tiles_only: bool) -> Option<WindowId> {
        let window = self.windows.get(&from)?;
        let origin = window.configured?.center();
        let mut best: Option<(i64, WindowId)> = None;
        for candidate in self.windows.values() {
            if candidate.id == from
                || candidate.workspace != window.workspace
                || !self.is_window_visible(candidate.id)
            {
                continue;
            }
            if tiles_only && candidate.floating.is_some() {
                continue;
            }
            let Some(center) = candidate.configured.map(|rect| rect.center()) else {
                continue;
            };
            let dx = i64::from(center.x - origin.x);
            let dy = i64::from(center.y - origin.y);
            let (primary, secondary) = match direction {
                Direction::Left if dx < 0 => (-dx, dy.abs()),
                Direction::Right if dx > 0 => (dx, dy.abs()),
                Direction::Up if dy < 0 => (-dy, dx.abs()),
                Direction::Down if dy > 0 => (dy, dx.abs()),
                _ => continue,
            };
            let score = primary + 2 * secondary;
            if best.is_none_or(|(current, _)| score < current) {
                best = Some((score, candidate.id));
            }
        }
        best.map(|(_, id)| id)
    }

    fn step_move(&mut self, id: WindowId, direction: Direction, queue: &mut Queue) {
        let Some(window) = self.windows.get(&id).filter(|window| {
            window.floating.is_some() && !window.flags.fullscreen && !window.flags.maximized
        }) else {
            return;
        };
        let Some(rect) = window.floating else {
            return;
        };
        let full = self.full_area(window.workspace);
        let delta = match direction {
            Direction::Left => Pos::new(-MOVE_STEP, 0),
            Direction::Right => Pos::new(MOVE_STEP, 0),
            Direction::Up => Pos::new(0, -MOVE_STEP),
            Direction::Down => Pos::new(0, MOVE_STEP),
        };
        self.settle_floating(id, keep_inside(rect.translate(delta), full), queue);
    }

    fn step_resize(&mut self, id: WindowId, direction: Direction, queue: &mut Queue) {
        let Some(window) = self.windows.get(&id).filter(|window| {
            window.floating.is_some() && !window.flags.fullscreen && !window.flags.maximized
        }) else {
            return;
        };
        let Some(rect) = window.floating else {
            return;
        };
        let min = window.min;
        let (anchor, dx, dy) = match direction {
            Direction::Left => (Anchor::BottomLeft, -RESIZE_STEP, 0),
            Direction::Right => (Anchor::BottomRight, RESIZE_STEP, 0),
            Direction::Up => (Anchor::TopRight, 0, -RESIZE_STEP),
            Direction::Down => (Anchor::BottomRight, 0, RESIZE_STEP),
        };
        let full = self.full_area(window.workspace);
        self.settle_floating(
            id,
            resize(rect, anchor, dx, dy, min).fit_inside(full),
            queue,
        );
    }

    fn drag(&mut self, drag: Drag, queue: &mut Queue) {
        match drag.phase {
            Phase::Start => {
                let ready = self.windows.get(&drag.window).filter(|window| {
                    window.floating.is_some() && !window.flags.fullscreen && !window.flags.maximized
                });
                if let Some(found) = ready {
                    self.drag = Some(DragState {
                        window: drag.window,
                        kind: drag.kind,
                        origin: found.floating.unwrap_or_default(),
                        pointer: drag.pointer,
                    });
                }
            }
            Phase::Update | Phase::End => {
                let Some(state) = self.drag else {
                    return;
                };
                if state.window != drag.window {
                    return;
                }
                let Some(found) = self.windows.get(&drag.window) else {
                    return;
                };
                let full = self.full_area(found.workspace);
                let rect = keep_inside(state.apply(drag.pointer, found.min), full);
                self.settle_floating(drag.window, rect, queue);
                if drag.phase == Phase::End {
                    self.drag = None;
                }
            }
        }
    }

    fn scratchpad(&mut self, id: WindowId, scratch: Scratch, queue: &mut Queue) {
        let hidden = self
            .windows
            .get(&id)
            .is_some_and(|found| Some(found.workspace) == self.scratch);
        if scratch == Scratch::Show || (scratch == Scratch::Toggle && hidden) {
            self.show_scratch(queue);
            return;
        }
        if !hidden && let Some(target) = self.scratch_workspace() {
            self.move_window(id, target, false, queue);
        }
    }

    fn show_scratch(&mut self, queue: &mut Queue) {
        let Some(scratch) = self.scratch else {
            return;
        };
        let candidate = self.pick_focus(scratch);
        let target = self
            .active_output
            .and_then(|output| self.active.get(&output).copied());
        if let (Some(candidate), Some(target)) = (candidate, target) {
            self.move_window(candidate, target, true, queue);
        }
    }

    fn layout_next(&mut self, queue: &mut Queue) {
        if let Some(workspace) = self.current_workspace()
            && let Some(next) = self.workspace(workspace).map(|found| found.layout.next())
        {
            self.layout_set(next, queue);
        }
    }

    fn layout_set(&mut self, mode: LayoutMode, queue: &mut Queue) {
        let Some(workspace) = self.current_workspace() else {
            return;
        };
        let Some(found) = self.workspace_mut(workspace) else {
            return;
        };
        let target = if found.layout == mode {
            found.previous.unwrap_or(found.layout.next())
        } else {
            mode
        };
        if target != found.layout {
            found.previous = Some(found.layout);
            found.layout = target;
            queue.effects.push(Effect::Layout {
                workspace,
                layout: target,
            });
            let tiles = found.tiles.clone();
            let floats = found.floats.clone();
            self.convert_workspace_layout(workspace, target, tiles, floats);
        }
        self.relayout_workspace(workspace, false, queue);
    }

    fn convert_workspace_layout(
        &mut self,
        workspace: WorkspaceId,
        target: LayoutMode,
        tiles: Vec<WindowId>,
        floats: Vec<WindowId>,
    ) {
        let area = self.work_area(workspace);
        if target == LayoutMode::Floating {
            for (index, id) in tiles.iter().enumerate() {
                let Some(found) = self.windows.get(id) else {
                    continue;
                };
                let rect = self.floating_rect(found.remembered, found.min, area);
                if let Some(found) = self.windows.get_mut(id) {
                    found.floating = Some(rect);
                    found.remembered = Some(rect);
                    found.tiled_index = Some(index);
                }
            }
            if let Some(found) = self.workspace_mut(workspace) {
                found.floats.extend(tiles);
                found.tiles.clear();
            }
            return;
        }
        let returning: Vec<WindowId> = floats
            .iter()
            .copied()
            .filter(|id| {
                self.windows
                    .get(id)
                    .is_some_and(|found| found.pinned != Some(true))
            })
            .collect();
        for id in returning {
            let index = self.windows.get(&id).and_then(|found| found.tiled_index);
            if let Some(found) = self.windows.get_mut(&id) {
                found.floating = None;
            }
            if let Some(found) = self.workspace_mut(workspace) {
                let at = index.unwrap_or(found.tiles.len()).min(found.tiles.len());
                found.tiles.insert(at, id);
                found.floats.retain(|found| *found != id);
            }
        }
    }

    fn run_action(&mut self, action: Action, queue: &mut Queue) {
        match action {
            Action::ConfigReset => self.reset(queue),
            Action::ConfigReload => queue.effects.push(Effect::Reload),
            Action::TerminalOpen => queue.effects.push(Effect::Launch(App::Terminal)),
            Action::LauncherToggle => queue
                .effects
                .push(Effect::Shell(ShellCommand::LauncherToggle)),
            Action::WorkspaceOverview => queue
                .effects
                .push(Effect::Shell(ShellCommand::WorkspaceOverview)),
            Action::QuickSettings => queue
                .effects
                .push(Effect::Shell(ShellCommand::QuickSettings)),
            Action::WindowSwitcher => queue
                .effects
                .push(Effect::Shell(ShellCommand::WindowSwitcher)),
            Action::SessionLock => queue.effects.push(Effect::Session(SessionCommand::Lock)),
            Action::SessionLogout => queue.effects.push(Effect::Session(SessionCommand::Logout)),
            Action::SessionRestart => queue.effects.push(Effect::Session(SessionCommand::Restart)),
            Action::SessionPowerOff => queue
                .effects
                .push(Effect::Session(SessionCommand::PowerOff)),
            Action::OutputNext => self.cycle_output(true, queue),
            Action::OutputPrevious => self.cycle_output(false, queue),
            Action::OutputSelect(number) => {
                if let Some(output) = self.outputs.get(number as usize - 1) {
                    let id = output.id;
                    self.focus_output(id, queue);
                }
            }
            Action::WorkspaceNext => self.step_workspace(true, queue),
            Action::WorkspacePrevious => self.step_workspace(false, queue),
            Action::WorkspaceSelect(number) => self.select_number(number, queue),
            Action::LayoutNext => self.layout_next(queue),
            Action::LayoutSet(mode) => self.layout_set(mode, queue),
            other if other.needs_window() => {
                let focus = self.focus.filter(|id| self.windows.contains_key(id));
                if let Some(id) = focus {
                    self.run_window_action(id, other, queue);
                }
            }
            _ => {}
        }
    }

    fn run_window_action(&mut self, id: WindowId, action: Action, queue: &mut Queue) {
        match action {
            Action::WindowClose => queue.effects.push(Effect::Close { window: id }),
            Action::WindowToggleFloating => self.toggle_floating(id, queue),
            Action::WindowToggleFullscreen => {
                let value = self
                    .windows
                    .get(&id)
                    .is_some_and(|found| !found.flags.fullscreen);
                self.set_flag(id, move |flags| flags.fullscreen = value, queue);
                self.set_focus(Some(id), queue);
            }
            Action::WindowMaximize => {
                let value = self
                    .windows
                    .get(&id)
                    .is_some_and(|found| !found.flags.maximized);
                self.set_flag(id, move |flags| flags.maximized = value, queue);
                self.set_focus(Some(id), queue);
            }
            Action::WindowMinimize => self.minimize(id, queue),
            Action::WindowRestore => {
                self.set_flag(id, |flags| flags.minimized = false, queue);
                self.set_focus(Some(id), queue);
            }
            Action::WindowSticky => {
                let value = self
                    .windows
                    .get(&id)
                    .is_some_and(|found| !found.flags.sticky);
                self.set_flag(id, move |flags| flags.sticky = value, queue);
            }
            Action::WindowFocus(direction) => {
                let next = self.neighbor(id, direction, false);
                self.set_focus(next, queue);
            }
            Action::WindowSwap(direction) => self.swap(id, direction, queue),
            Action::WindowMove(direction) => self.step_move(id, direction, queue),
            Action::WindowResize(direction) => self.step_resize(id, direction, queue),
            Action::WindowScratchpad(scratch) => self.scratchpad(id, scratch, queue),
            Action::WorkspaceMoveWindow(number) => {
                if let Some(target) = self.ensure_workspace(number, self.active_output, true) {
                    self.move_window(id, target, false, queue);
                }
            }
            Action::WorkspaceMoveWindowNext => self.move_window_step(id, true, queue),
            Action::WorkspaceMoveWindowPrevious => self.move_window_step(id, false, queue),
            Action::OutputMoveWindow => self.move_window_output(id, queue),
            _ => {}
        }
    }

    fn swap(&mut self, id: WindowId, direction: Direction, queue: &mut Queue) {
        let Some(other) = self.neighbor(id, direction, true) else {
            return;
        };
        let Some(workspace) = self.windows.get(&id).map(|found| found.workspace) else {
            return;
        };
        if let Some(found) = self.workspace_mut(workspace) {
            let first = found.tiles.iter().position(|found| *found == id);
            let second = found.tiles.iter().position(|found| *found == other);
            if let (Some(first), Some(second)) = (first, second) {
                found.tiles.swap(first, second);
            }
        }
        self.relayout_workspace(workspace, false, queue);
    }

    fn move_window_step(&mut self, id: WindowId, forward: bool, queue: &mut Queue) {
        let Some(workspace) = self.windows.get(&id).map(|found| found.workspace) else {
            return;
        };
        let numbers = self.workspace_numbers();
        let number = self.workspace(workspace).map_or(1, |found| found.number);
        let Some(index) = numbers.iter().position(|found| *found == number) else {
            return;
        };
        let target = if forward {
            match numbers.get(index + 1) {
                Some(found) => Some(*found),
                None if self.config.workspaces.dynamic => {
                    Some(numbers.last().copied().unwrap_or(0) + 1)
                }
                None => None,
            }
        } else if index > 0 {
            Some(numbers[index - 1])
        } else {
            None
        };
        if let Some(number) = target
            && let Some(target) =
                self.ensure_workspace(number, self.active_output, self.config.workspaces.dynamic)
        {
            self.move_window(id, target, false, queue);
        }
    }

    fn move_window_output(&mut self, id: WindowId, queue: &mut Queue) {
        let count = self.outputs.len();
        if count < 2 {
            return;
        }
        let owner = self
            .windows
            .get(&id)
            .and_then(|found| found.output)
            .or(self.active_output);
        let index = owner
            .and_then(|owner| self.outputs.iter().position(|output| output.id == owner))
            .unwrap_or(0);
        let Some(next) = self.outputs.get((index + 1) % count) else {
            return;
        };
        if let Some(target) = self.active.get(&next.id).copied() {
            let output = next.id;
            self.move_window(id, target, true, queue);
            self.focus_output(output, queue);
        }
    }

    fn candidate(&mut self, text: String, queue: &mut Queue) {
        match Config::parse(&text) {
            Ok(config) => {
                self.previous = Some(std::mem::replace(&mut self.config, config));
                self.apply_config(queue);
                queue.effects.push(Effect::Config(ConfigOutcome::Accepted));
            }
            Err(diagnostics) => queue
                .effects
                .push(Effect::Config(ConfigOutcome::Rejected(diagnostics))),
        }
    }

    fn rollback(&mut self, queue: &mut Queue) {
        if let Some(previous) = self.previous.take() {
            self.config = previous;
            self.apply_config(queue);
            queue.effects.push(Effect::Config(ConfigOutcome::Accepted));
        }
    }

    fn reset(&mut self, queue: &mut Queue) {
        self.previous = Some(self.config.clone());
        self.config = Config::default();
        self.apply_config(queue);
        queue.effects.push(Effect::Config(ConfigOutcome::Reset));
    }

    fn apply_config(&mut self, queue: &mut Queue) {
        queue
            .effects
            .push(Effect::Bindings(self.config.bindings.iter().collect()));
        let visible: Vec<WorkspaceId> = self.active.values().copied().collect();
        for workspace in visible {
            self.relayout_workspace(workspace, false, queue);
        }
    }
}

fn flush(queue: Queue) -> Vec<Effect> {
    let Queue {
        mut effects,
        configure,
        state,
        visibility,
        raise,
        focus,
    } = queue;
    if let Some(window) = focus {
        effects.push(Effect::Focus { window });
    }
    for window in raise {
        effects.push(Effect::Raise { window });
    }
    let touched: BTreeSet<WindowId> = configure
        .keys()
        .chain(state.keys())
        .chain(visibility.keys())
        .copied()
        .collect();
    for window in touched {
        if let Some(&rect) = configure.get(&window) {
            effects.push(Effect::Configure { window, rect });
        }
        if let Some(&flags) = state.get(&window) {
            effects.push(Effect::State { window, flags });
        }
        if let Some(&show) = visibility.get(&window) {
            effects.push(if show {
                Effect::Show { window }
            } else {
                Effect::Hide { window }
            });
        }
    }
    effects
}

fn keep_inside(rect: Rect, area: Rect) -> Rect {
    if rect.intersects(area) {
        rect
    } else {
        rect.fit_inside(area)
    }
}

fn resize(origin: Rect, anchor: Anchor, dx: i32, dy: i32, min: Size) -> Rect {
    let mut rect = origin;
    let floor_w = min.w.max(1);
    let floor_h = min.h.max(1);
    if matches!(anchor, Anchor::Left | Anchor::TopLeft | Anchor::BottomLeft) {
        rect.w = (origin.w - dx).max(floor_w);
        rect.x = origin.right() - rect.w;
    }
    if matches!(
        anchor,
        Anchor::Right | Anchor::TopRight | Anchor::BottomRight
    ) {
        rect.w = (origin.w + dx).max(floor_w);
    }
    if matches!(anchor, Anchor::Top | Anchor::TopLeft | Anchor::TopRight) {
        rect.h = (origin.h - dy).max(floor_h);
        rect.y = origin.bottom() - rect.h;
    }
    if matches!(
        anchor,
        Anchor::Bottom | Anchor::BottomLeft | Anchor::BottomRight
    ) {
        rect.h = (origin.h + dy).max(floor_h);
    }
    rect
}

impl DragState {
    fn apply(&self, pointer: Pos, min: Size) -> Rect {
        let dx = pointer.x - self.pointer.x;
        let dy = pointer.y - self.pointer.y;
        match self.kind {
            DragKind::Move => self.origin.translate(Pos::new(dx, dy)),
            DragKind::Resize(anchor) => resize(self.origin, anchor, dx, dy, min),
        }
    }
}
