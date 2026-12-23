//! Built-in themes compiled to `.lumink` bytes. Pass the bytes to
//! `Theme::from_bytes`. Enable `catalog` to enumerate themes at runtime.

#[cfg(feature = "catalog")]
mod catalog;

#[cfg(feature = "catalog")]
pub use catalog::ThemeEntry;

macro_rules! theme {
    ($($name:ident => $source:literal,)+) => {
        $(
            #[doc = concat!("Get the portable bytes for the `", stringify!($name), "` theme.")]
            pub const fn $name() -> &'static [u8] {
                use lumink_theme_compiler::constant;
                const SOURCE: &str = include_str!($source);
                const LAYOUT: constant::Layout = constant::layout(SOURCE);
                const BYTES: [u8; LAYOUT.bytes] = constant::compile::<
                    { LAYOUT.bytes },
                    { LAYOUT.entries },
                    { LAYOUT.text },
                >(SOURCE);
                &BYTES
            }
        )+

        #[cfg(feature = "catalog")]
        /// The built-in themes available for selection.
        pub static THEMES: &[ThemeEntry] = &[
            $({
                use lumink_theme_compiler::constant;
                const SOURCE: &str = include_str!($source);
                const NAME: [u8; { constant::layout(SOURCE).name }] =
                    constant::display_name(SOURCE);
                const LABEL: &str = match str::from_utf8(&NAME) {
                    Ok(label) => label,
                    Err(_) => panic!("theme name must be UTF-8"),
                };
                ThemeEntry::new($source, LABEL, $name)
            },)+
        ];

        #[cfg(test)]
        mod tests {
            use std::{collections::BTreeSet, fs, path::Path};

            use lumink_core::Theme;
            use lumink_theme_compiler::ThemeSource;

            $(
                #[test]
                fn $name() {
                    const BYTES: &[u8] = super::$name();
                    let source = ThemeSource::from_json(include_bytes!($source)).unwrap();
                    assert_eq!(BYTES, source.compile().unwrap());
                    Theme::from_bytes(BYTES).unwrap();
                }
            )+

            #[test]
            fn every_source_has_a_checked_export() {
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
                let mut actual = BTreeSet::new();
                for family in fs::read_dir(&root).unwrap() {
                    let path = family.unwrap().path();
                    if !path.is_dir() {
                        continue;
                    }
                    for entry in fs::read_dir(path).unwrap() {
                        let path = entry.unwrap().path();
                        if path.extension().is_some_and(|ext| ext == "json") {
                            actual.insert(path);
                        }
                    }
                }
                let expected = BTreeSet::from([$(root.join($source),)+]);
                assert_eq!(actual, expected);
            }
        }
    };
}

theme! {
    andromeeda => "andromeda/andromeeda.json",
    aura_dark => "aura/aura-dark.json",
    aura_dark_soft_text => "aura/aura-dark-soft-text.json",
    aurora => "aurora/aurora.json",
    ayu_dark => "ayu/ayu-dark.json",
    ayu_light => "ayu/ayu-light.json",
    ayu_mirage => "ayu/ayu-mirage.json",
    bamboo_light => "bamboo/bamboo-light.json",
    bamboo_multiplex => "bamboo/bamboo-multiplex.json",
    bamboo_vulgaris => "bamboo/bamboo-vulgaris.json",
    catppuccin_frappe => "catppuccin/catppuccin-frappe.json",
    catppuccin_latte => "catppuccin/catppuccin-latte.json",
    catppuccin_macchiato => "catppuccin/catppuccin-macchiato.json",
    catppuccin_mocha => "catppuccin/catppuccin-mocha.json",
    cobalt2 => "cobalt2/cobalt2.json",
    dark_plus => "vscode-defaults/dark-plus.json",
    dracula => "dracula/dracula.json",
    dracula_alucard => "dracula/dracula-alucard.json",
    everblush => "everblush/everblush.json",
    everforest_dark => "everforest/everforest-dark.json",
    everforest_light => "everforest/everforest-light.json",
    flexoki_dark => "flexoki/flexoki-dark.json",
    flexoki_light => "flexoki/flexoki-light.json",
    github_dark => "github/github-dark.json",
    github_dark_default => "github/github-dark-default.json",
    github_dark_dimmed => "github/github-dark-dimmed.json",
    github_light => "github/github-light.json",
    github_light_default => "github/github-light-default.json",
    gruvbox_dark_hard => "gruvbox/gruvbox-dark-hard.json",
    gruvbox_dark_medium => "gruvbox/gruvbox-dark-medium.json",
    gruvbox_dark_soft => "gruvbox/gruvbox-dark-soft.json",
    gruvbox_light_hard => "gruvbox/gruvbox-light-hard.json",
    gruvbox_light_medium => "gruvbox/gruvbox-light-medium.json",
    gruvbox_light_soft => "gruvbox/gruvbox-light-soft.json",
    gruvbox_material => "gruvbox-material/gruvbox-material.json",
    halcyon => "halcyon/halcyon.json",
    horizon => "horizon/horizon.json",
    horizon_bright => "horizon/horizon-bright.json",
    houston => "houston/houston.json",
    kanagawa_dragon => "kanagawa/kanagawa-dragon.json",
    kanagawa_lotus => "kanagawa/kanagawa-lotus.json",
    kanagawa_wave => "kanagawa/kanagawa-wave.json",
    light_plus => "vscode-defaults/light-plus.json",
    material_theme => "material-theme/material-theme.json",
    material_theme_darker => "material-theme/material-theme-darker.json",
    material_theme_lighter => "material-theme/material-theme-lighter.json",
    material_theme_ocean => "material-theme/material-theme-ocean.json",
    material_theme_palenight => "material-theme/material-theme-palenight.json",
    melange_dark => "melange/melange-dark.json",
    melange_light => "melange/melange-light.json",
    min_dark => "min/min-dark.json",
    min_light => "min/min-light.json",
    monokai => "monokai/monokai.json",
    night_owl => "night-owl/night-owl.json",
    night_owl_light => "night-owl/night-owl-light.json",
    nord => "nord/nord.json",
    one_dark => "one/one-dark.json",
    one_dark_pro => "one/one-dark-pro.json",
    one_light => "one/one-light.json",
    papercolor_dark => "papercolor/papercolor-dark.json",
    papercolor_light => "papercolor/papercolor-light.json",
    plastic => "plastic/plastic.json",
    poimandres => "poimandres/poimandres.json",
    poimandres_storm => "poimandres/poimandres-storm.json",
    poimandres_white => "poimandres/poimandres-white.json",
    quiet_light => "quiet-light/quiet-light.json",
    red => "red/red.json",
    rose_pine => "rose-pine/rose-pine.json",
    rose_pine_dawn => "rose-pine/rose-pine-dawn.json",
    rose_pine_moon => "rose-pine/rose-pine-moon.json",
    sequoia_monochrome => "sequoia/sequoia-monochrome.json",
    sequoia_monochrome_light => "sequoia/sequoia-monochrome-light.json",
    sequoia_moonlight => "sequoia/sequoia-moonlight.json",
    sequoia_moonlight_light => "sequoia/sequoia-moonlight-light.json",
    sequoia_retro => "sequoia/sequoia-retro.json",
    sequoia_retro_light => "sequoia/sequoia-retro-light.json",
    serendipity_midnight => "serendipity/serendipity-midnight.json",
    serendipity_midnight_electric => "serendipity/serendipity-midnight-electric.json",
    serendipity_morning => "serendipity/serendipity-morning.json",
    serendipity_sunset => "serendipity/serendipity-sunset.json",
    snazzy_light => "snazzy-light/snazzy-light.json",
    solarized_dark => "solarized/solarized-dark.json",
    solarized_light => "solarized/solarized-light.json",
    sonokai => "sonokai/sonokai.json",
    sonokai_andromeda => "sonokai/sonokai-andromeda.json",
    sonokai_atlantis => "sonokai/sonokai-atlantis.json",
    sonokai_espresso => "sonokai/sonokai-espresso.json",
    sonokai_maia => "sonokai/sonokai-maia.json",
    sonokai_shusia => "sonokai/sonokai-shusia.json",
    synthwave_84 => "synthwave-84/synthwave-84.json",
    tokyo_night => "tokyo-night/tokyo-night.json",
    tokyo_night_light => "tokyo-night/tokyo-night-light.json",
    tokyo_night_storm => "tokyo-night/tokyo-night-storm.json",
    tomorrow => "tomorrow/tomorrow.json",
    tomorrow_night => "tomorrow/tomorrow-night.json",
    vesper => "vesper/vesper.json",
    vitesse_black => "vitesse/vitesse-black.json",
    vitesse_dark => "vitesse/vitesse-dark.json",
    vitesse_light => "vitesse/vitesse-light.json",
}
