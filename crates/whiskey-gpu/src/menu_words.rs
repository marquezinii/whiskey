//! The words of the status lines the layer's parts give the settings menu
//! over the game (F10, `whiskey_hle`'s settings): in the menu's language,
//! English or Portuguese (Brazil), which the menu passes down (`pt`).
//!
//! A line says why an upscaler, a frame generator, Reflex or the sharpening
//! is not there with the reason its part found. The reasons in fixed words
//! the layer gives (and the start of those that carry a code, a path or the
//! runtime's own words after it) are put into Portuguese here; what follows
//! such a start, a driver's status or a file's name, is shown as it came.

use std::borrow::Cow;

/// `en` or `pt_text`, as the menu's language is.
pub(crate) fn tr<'a>(pt: bool, en: &'a str, pt_text: &'a str) -> &'a str {
    if pt { pt_text } else { en }
}

/// The layer's reasons in fixed words, English and Portuguese: those the
/// program gives when it readies the upscaler (`apps/whiskey`), and those of
/// `crate::dlss`, `crate::dlssfg`, `crate::reflex` and `crate::sharpen`.
const REASONS: &[(&str, &str)] = &[
    ("a hook of the title's upscaler was not placed", "um gancho do upscaler do jogo não foi colocado"),
    ("no hooks for this build (the upscaler's pick)", "sem ganchos para este build (a escolha do upscaler)"),
    ("neither DLSS nor FSR is there", "nem DLSS nem FSR estão presentes"),
    ("not readied", "não preparado"),
    ("DLSS needs a newer driver", "o DLSS precisa de um driver mais novo"),
    (
        "the layer does not answer the title's upscaler, and the frame's depth and motion vectors come from its dispatch",
        "a camada não responde pelo upscaler do jogo, e a profundidade e os vetores de movimento do quadro vêm do dispatch dele",
    ),
    ("no hook for this build (the title's viewport records): no camera", "sem gancho para este build (os registros de viewport do jogo): sem câmera"),
    ("Streamline is not set up", "o Streamline não está preparado"),
    ("AMD's FidelityFX runtime offers no frame generation on this card", "o runtime FidelityFX da AMD não oferece geração de quadros nesta placa"),
    ("no nvapi64.dll: the card's driver is not NVIDIA's", "sem nvapi64.dll: o driver da placa não é da NVIDIA"),
];

/// The starts of the layer's reasons that carry something after them (a
/// symbol, a code, a path, another reason), English and Portuguese.
const STARTS: &[(&str, &str)] = &[
    ("given up for the rest of the run: ", "abandonado pelo resto da sessão: "),
    ("AMD's FidelityFX runtime is not there: ", "o runtime FidelityFX da AMD não está presente: "),
    ("the FidelityFX runtime offers no upscaler on this device (", "o runtime FidelityFX não oferece upscaler neste dispositivo ("),
    ("no import ", "sem a importação "),
    ("no NGX core (", "sem o núcleo do NGX ("),
    ("the NGX core has no ", "o núcleo do NGX não tem "),
    ("NGX init refused (", "o NGX recusou o início ("),
    ("NGX gave no capability parameters (", "o NGX não deu os parâmetros de capacidade ("),
    ("DLSS is not available (", "o DLSS não está disponível ("),
    ("NVAPI has no ", "a NVAPI não tem "),
    ("its heap or root signature (", "seu heap ou root signature ("),
    ("its pipeline, HDR ", "seu pipeline, HDR "),
];

/// A reason a part of the layer gave, in the menu's language: in Portuguese
/// where it is one of the layer's fixed ones or starts as one of them (what
/// follows a start that is itself a reason, as for a generator given up,
/// put into Portuguese too); any other as it came.
pub(crate) fn reason(why: &str, pt: bool) -> Cow<'_, str> {
    if !pt {
        return Cow::Borrowed(why);
    }
    if let Some(&(_, pt_text)) = REASONS.iter().find(|(en, _)| *en == why) {
        return Cow::Borrowed(pt_text);
    }
    for &(en, pt_text) in STARTS {
        if let Some(rest) = why.strip_prefix(en) {
            return Cow::Owned(format!("{pt_text}{}", reason(rest, pt)));
        }
    }
    Cow::Borrowed(why)
}

/// The room of a status line: one row of the menu's panel
/// (`whiskey_hle` settings' menu, 76 columns less the margins).
#[cfg(test)]
pub(crate) const ROOM: usize = 74;

#[cfg(test)]
mod tests {
    use super::{REASONS, STARTS, reason};

    #[test]
    fn every_fixed_reason_and_start_is_in_portuguese() {
        for &(en, pt) in REASONS.iter().chain(STARTS) {
            assert!(!pt.is_empty() && pt != en, "{en}");
            assert_eq!(reason(en, true), pt, "{en}");
            assert_eq!(reason(en, false), en, "English as it came: {en}");
        }
    }

    #[test]
    fn a_reason_with_a_code_keeps_the_code_and_a_reason_inside_another_is_put_into_portuguese() {
        assert_eq!(reason("no import ffxQuery", true), "sem a importação ffxQuery");
        assert_eq!(reason("NGX init refused (0xbad00001; core x)", true), "o NGX recusou o início (0xbad00001; core x)");
        assert_eq!(
            reason("given up for the rest of the run: Streamline is not set up", true),
            "abandonado pelo resto da sessão: o Streamline não está preparado"
        );
        assert_eq!(reason("NvAPI_Initialize: status -3", true), "NvAPI_Initialize: status -3", "the driver's words as they came");
    }
}
