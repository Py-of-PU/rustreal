//! Compact tabbed dock layout inspired by the atelier editor.
//!
//! Every slot owns a set of tabs and one active tab. Panels can be moved
//! between slots by dragging a tab or through its context menu.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum PanelId {
    Explorer,
    Properties,
    Viewport,
    Output,
    Content,
    Scripts,
    Animation,
    Ui,
    Lighting,
    Shaders,
}

impl PanelId {
    pub const ALL: [PanelId; 10] = [
        PanelId::Explorer,
        PanelId::Properties,
        PanelId::Viewport,
        PanelId::Output,
        PanelId::Content,
        PanelId::Scripts,
        PanelId::Animation,
        PanelId::Ui,
        PanelId::Lighting,
        PanelId::Shaders,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PanelId::Explorer => "Explorer",
            PanelId::Properties => "Properties",
            PanelId::Viewport => "Viewport",
            PanelId::Output => "Output",
            PanelId::Content => "Content",
            PanelId::Scripts => "Scripts",
            PanelId::Animation => "Animation",
            PanelId::Ui => "UI",
            PanelId::Lighting => "Lighting",
            PanelId::Shaders => "Shaders",
        }
    }

    pub fn default_slot(self) -> Slot {
        match self {
            PanelId::Explorer | PanelId::Properties => Slot::Left,
            PanelId::Viewport => Slot::Center,
            PanelId::Output
            | PanelId::Content
            | PanelId::Scripts
            | PanelId::Animation
            | PanelId::Ui
            | PanelId::Lighting
            | PanelId::Shaders => Slot::Bottom,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Left,
    Center,
    Right,
    Bottom,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::Left, Slot::Center, Slot::Right, Slot::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Slot::Left => "Left",
            Slot::Center => "Center",
            Slot::Right => "Right",
            Slot::Bottom => "Bottom",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DockLayout {
    pub slots: Vec<(Slot, Vec<PanelId>)>,
    pub active: Vec<(Slot, PanelId)>,
    pub left_width: f32,
    pub right_width: f32,
    pub bottom_height: f32,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self {
            slots: vec![
                (Slot::Left, vec![PanelId::Explorer, PanelId::Properties]),
                (Slot::Center, vec![PanelId::Viewport]),
                (Slot::Right, Vec::new()),
                (
                    Slot::Bottom,
                    vec![
                        PanelId::Output,
                        PanelId::Content,
                        PanelId::Scripts,
                        PanelId::Animation,
                        PanelId::Ui,
                        PanelId::Lighting,
                        PanelId::Shaders,
                    ],
                ),
            ],
            active: vec![
                (Slot::Left, PanelId::Explorer),
                (Slot::Center, PanelId::Viewport),
                (Slot::Bottom, PanelId::Output),
            ],
            left_width: 250.0,
            right_width: 250.0,
            bottom_height: 250.0,
        }
    }
}

impl DockLayout {
    pub fn panels(&self, slot: Slot) -> &[PanelId] {
        self.slots
            .iter()
            .find(|(candidate, _)| *candidate == slot)
            .map(|(_, panels)| panels.as_slice())
            .unwrap_or(&[])
    }

    pub fn panels_mut(&mut self, slot: Slot) -> &mut Vec<PanelId> {
        if !self.slots.iter().any(|(candidate, _)| *candidate == slot) {
            self.slots.push((slot, Vec::new()));
        }
        let index = self
            .slots
            .iter()
            .position(|(candidate, _)| *candidate == slot)
            .expect("slot was added above");
        &mut self.slots[index].1
    }

    pub fn active(&self, slot: Slot) -> Option<PanelId> {
        self.active
            .iter()
            .find(|(candidate, _)| *candidate == slot)
            .map(|(_, panel)| *panel)
            .filter(|panel| self.panels(slot).contains(panel))
            .or_else(|| self.panels(slot).first().copied())
    }

    pub fn set_active(&mut self, panel: PanelId) {
        let slot = self.slot_of(panel).unwrap_or_else(|| panel.default_slot());
        self.active.retain(|(candidate, _)| *candidate != slot);
        self.active.push((slot, panel));
    }

    pub fn slot_of(&self, panel: PanelId) -> Option<Slot> {
        self.slots
            .iter()
            .find(|(_, panels)| panels.contains(&panel))
            .map(|(slot, _)| *slot)
    }

    pub fn move_panel(&mut self, panel: PanelId, target: Slot) {
        for (_, panels) in &mut self.slots {
            panels.retain(|candidate| *candidate != panel);
        }
        let list = self.panels_mut(target);
        if !list.contains(&panel) {
            list.push(panel);
        }
        self.set_active(panel);
    }

    pub fn close(&mut self, panel: PanelId) {
        for (_, panels) in &mut self.slots {
            panels.retain(|candidate| *candidate != panel);
        }
        self.active.retain(|(_, candidate)| *candidate != panel);
    }

    pub fn toggle(&mut self, panel: PanelId) {
        if self.slot_of(panel).is_some() && self.panels(self.slot_of(panel).unwrap()).len() > 1 {
            self.close(panel);
            return;
        }
        if self.slot_of(panel).is_some() {
            self.close(panel);
        } else {
            let slot = panel.default_slot();
            self.panels_mut(slot).push(panel);
            self.set_active(panel);
        }
    }

    pub fn has(&self, panel: PanelId) -> bool {
        self.slot_of(panel).is_some()
    }

    pub fn reset(&mut self) {
        *self = DockLayout::default();
    }
}
