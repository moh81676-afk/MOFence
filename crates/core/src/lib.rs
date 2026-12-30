//! Shared domain models and layout logic for MO Fence.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct Point { pub x: f32, pub y: f32 }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct Size { pub width: f32, pub height: f32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FenceItem {
    pub id: Uuid,
    pub path: String,
    pub display_name: String,
}

impl FenceItem {
    pub fn from_path(path: impl Into<String>) -> Self {
        let path = path.into();
        let display_name = std::path::Path::new(&path)
            .file_name().and_then(|s| s.to_str()).unwrap_or(&path).to_owned();
        Self { id: Uuid::new_v4(), path, display_name }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fence {
    pub id: Uuid,
    pub title: String,
    pub position: Point,
    pub size: Size,
    pub items: Vec<FenceItem>,
    pub collapsed: bool,
    #[serde(default)]
    pub locked: bool,
}

impl Fence {
    pub fn new(title: impl Into<String>, position: Point) -> Self {
        Self { id: Uuid::new_v4(), title: title.into(), position,
            size: Size { width: 320.0, height: 240.0 }, items: vec![], collapsed: false, locked: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace { pub id: Uuid, pub name: String, pub fences: Vec<Fence> }

impl Workspace {
    pub fn new(name: impl Into<String>) -> Self {
        Self { id: Uuid::new_v4(), name: name.into(), fences: vec![] }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub language: String,
    pub glass_opacity: f32,
    pub auto_arrange: bool,
    pub active_workspace: usize,
    pub workspaces: Vec<Workspace>,
    #[serde(default)]
    pub theme: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut workspace = Workspace::new("Main workspace");
        workspace.fences.push(Fence::new("My files", Point { x: 80.0, y: 100.0 }));
        Self { language: "en".into(), glass_opacity: 0.82, auto_arrange: true,
            active_workspace: 0, workspaces: vec![workspace], theme: "midnight".into() }
    }
}

impl AppConfig {
    pub fn active_workspace_mut(&mut self) -> Option<&mut Workspace> {
        self.workspaces.get_mut(self.active_workspace)
    }
    pub fn add_workspace(&mut self, name: impl Into<String>) {
        self.workspaces.push(Workspace::new(name));
        self.active_workspace = self.workspaces.len() - 1;
    }
}

impl Fence {
    /// Adds a reference to a file or folder. Returns false if it is already in the fence.
    /// The file itself is never moved.
    pub fn add_path(&mut self, path: impl Into<String>) -> bool {
        let path = path.into();
        if self.items.iter().any(|i| i.path.to_lowercase() == path.to_lowercase()) { return false; }
        self.items.push(FenceItem::from_path(path));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_paths_are_ignored_case_insensitively() {
        let mut f = Fence::new("t", Point::default());
        assert!(f.add_path("C:\\A\\File.txt"));
        assert!(!f.add_path("c:\\a\\file.TXT"));
        assert_eq!(f.items.len(), 1);
    }
}
