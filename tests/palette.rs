use nplayaim::palette::{Palette, contrast};

fn assert_readable(p: &Palette, what: &str) {
    for surface in [p.bg, p.sidebar, p.card, p.control] {
        for color in [p.text, p.muted, p.accent_text, p.ok, p.warn, p.danger] {
            assert!(
                contrast(color, surface) >= 4.5,
                "{what}: {color:?} on {surface:?}"
            );
        }
    }
    assert!(contrast(p.text, p.selected) >= 4.5, "{what}: selected");
    assert!(contrast(p.on_accent, p.accent) >= 4.5, "{what}: on accent");
}

#[test]
fn any_accent_stays_readable_in_both_themes() {
    for dark in [true, false] {
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let accent = [r as u8, g as u8, b as u8];
                    let p = Palette::fallback(dark, Some(accent));
                    assert_eq!((p.dark, p.accent), (dark, accent));
                    assert_readable(&p, "fallback");
                }
            }
        }
    }
}

#[test]
fn controls_stand_out_on_cards() {
    let flat = "[Colors:Window]\nBackgroundNormal=239,240,241\nForegroundNormal=35,38,41\n\
        [Colors:View]\nBackgroundNormal=255,255,255\n[Colors:Button]\nBackgroundNormal=252,252,252\n\
        [Colors:Selection]\nBackgroundNormal=61,174,233\n";
    let p = Palette::from_kdeglobals(flat).unwrap();
    assert!(!p.dark && contrast(p.control, p.card) >= 1.15);
    assert_readable(&p, "light");
}

#[test]
fn reads_the_kde_color_scheme() {
    let file = "[Colors:Button]\nBackgroundNormal=34,34,40\n\
        [Colors:Selection]\nBackgroundNormal=97,65,40\n\
        [Colors:View]\nBackgroundNormal=23,23,27\n\
        [Colors:Window]\nBackgroundNormal=11,11,14\nBackgroundAlternate=26,26,31\n\
        ForegroundNormal=245,245,248\nForegroundInactive=152,152,162\n\
        [General]\nAccentColor=130,84,46\nName=x,y\n";
    let p = Palette::from_kdeglobals(file).unwrap();
    assert!(p.dark);
    assert_eq!(
        (p.bg, p.sidebar, p.card, p.control),
        ([11, 11, 14], [26, 26, 31], [23, 23, 27], [34, 34, 40])
    );
    assert_eq!((p.text, p.accent), ([245, 245, 248], [130, 84, 46]));
    assert_ne!(
        p.accent_text, p.accent,
        "a dark accent is lightened for text"
    );
    assert_readable(&p, "kde");

    let without_accent = file.replace("AccentColor=130,84,46\n", "");
    assert_eq!(
        Palette::from_kdeglobals(&without_accent).unwrap().accent,
        [97, 65, 40]
    );
    assert_eq!(
        Palette::from_kdeglobals("[General]\nAccentColor=1,2,3\n"),
        None
    );
    assert_eq!(Palette::from_kdeglobals(""), None);
}
