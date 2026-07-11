//! Contains settings used to select Zed's modal editing family.
//!
//! This is in its own crate as we want other crates to be able to enable or
//! disable modal editing modes without having to depend on the `vim` crate in its
//! entirety.

use gpui::App;
use settings::{RegisterSetting, Settings, SettingsContent};

#[derive(RegisterSetting)]
pub struct VimModeSetting(pub bool);

impl Settings for VimModeSetting {
    fn from_settings(content: &SettingsContent) -> Self {
        Self(content.vim_mode.unwrap())
    }
}

impl VimModeSetting {
    pub fn is_enabled(cx: &App) -> bool {
        Self::try_get(cx)
            .map(|vim_mode| vim_mode.0)
            .unwrap_or(false)
    }
}

#[derive(RegisterSetting)]
pub struct HelixModeSetting(pub bool);

impl HelixModeSetting {
    pub fn is_enabled(cx: &App) -> bool {
        Self::try_get(cx)
            .map(|helix_mode| helix_mode.0)
            .unwrap_or(false)
    }
}

impl Settings for HelixModeSetting {
    fn from_settings(content: &SettingsContent) -> Self {
        Self(content.helix_mode.unwrap())
    }
}

#[derive(RegisterSetting)]
pub struct MeowModeSetting(pub bool);

impl MeowModeSetting {
    pub fn is_enabled(cx: &App) -> bool {
        Self::try_get(cx)
            .map(|meow_mode| meow_mode.0)
            .unwrap_or(false)
    }
}

impl Settings for MeowModeSetting {
    fn from_settings(content: &SettingsContent) -> Self {
        Self(content.meow_mode.unwrap())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModalEditingMode {
    Vim,
    Helix,
    Meow,
}

impl ModalEditingMode {
    pub fn active(cx: &App) -> Option<Self> {
        Self::resolve(
            VimModeSetting::is_enabled(cx),
            HelixModeSetting::is_enabled(cx),
            MeowModeSetting::is_enabled(cx),
        )
    }

    pub fn from_settings(content: &SettingsContent) -> Option<Self> {
        Self::resolve(
            content.vim_mode.unwrap_or(false),
            content.helix_mode.unwrap_or(false),
            content.meow_mode.unwrap_or(false),
        )
    }

    pub fn override_global(mode: Option<Self>, cx: &mut App) {
        match mode {
            Some(Self::Vim) => {
                VimModeSetting::override_global(VimModeSetting(true), cx);
                HelixModeSetting::override_global(HelixModeSetting(false), cx);
                MeowModeSetting::override_global(MeowModeSetting(false), cx);
            }
            Some(Self::Helix) => {
                HelixModeSetting::override_global(HelixModeSetting(true), cx);
                VimModeSetting::override_global(VimModeSetting(false), cx);
                MeowModeSetting::override_global(MeowModeSetting(false), cx);
            }
            Some(Self::Meow) => {
                MeowModeSetting::override_global(MeowModeSetting(true), cx);
                VimModeSetting::override_global(VimModeSetting(false), cx);
                HelixModeSetting::override_global(HelixModeSetting(false), cx);
            }
            None => {
                VimModeSetting::override_global(VimModeSetting(false), cx);
                HelixModeSetting::override_global(HelixModeSetting(false), cx);
                MeowModeSetting::override_global(MeowModeSetting(false), cx);
            }
        }
    }

    fn resolve(vim_enabled: bool, helix_enabled: bool, meow_enabled: bool) -> Option<Self> {
        if meow_enabled {
            Some(Self::Meow)
        } else if helix_enabled {
            Some(Self::Helix)
        } else if vim_enabled {
            Some(Self::Vim)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_editing_mode_uses_meow_helix_vim_precedence() {
        let mut settings = SettingsContent::default();
        assert_eq!(ModalEditingMode::from_settings(&settings), None);

        settings.vim_mode = Some(true);
        assert_eq!(
            ModalEditingMode::from_settings(&settings),
            Some(ModalEditingMode::Vim)
        );

        settings.helix_mode = Some(true);
        assert_eq!(
            ModalEditingMode::from_settings(&settings),
            Some(ModalEditingMode::Helix)
        );

        settings.meow_mode = Some(true);
        assert_eq!(
            ModalEditingMode::from_settings(&settings),
            Some(ModalEditingMode::Meow)
        );
    }
}
