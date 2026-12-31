//! Every language there is a speech model for, and where the models come from. A model file holds one or a few languages.

/// The commit of TinyASR whose models these are; the code in `vendor/tinyasr` is from the same one.
const SOURCE: &str = "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models/";

/// A file to download: packed with gzip. `git` is the number git gives its content, which GitHub shows too.
#[derive(Debug, PartialEq)]
pub struct Model { pub name: &'static str, pub size: u32, pub git: &'static str }
impl Model { pub fn url(&self) -> String { format!("{SOURCE}{}.gz", self.name) } }

/// Hears where speech is. Always needed.
pub static VAD: Model = Model { name: "silero_vad.onnx", size: 1936861, git: "a7c248644718ed29544de783889463a292995045" };
/// Hears which language it is. Needed for `AUTO`.
pub static LID: Model = Model { name: "tinylid.bin", size: 3878012, git: "80dfd7679551ab9c2e8e4319e77810aeadea3dd8" };
/// Stands for: listen, and choose among the languages that are on this device.
pub const AUTO: &str = "auto";

/// `name` is "Language" or "Language (kind)"; the kinds of one language sound alike or are written differently.
#[derive(Debug, PartialEq)]
pub struct Lang { pub code: &'static str, pub name: &'static str, pub model: &'static Model }
impl Lang {
    pub fn language(&self) -> &'static str { self.name.split(" (").next().unwrap_or(self.name) }
    pub fn kind(&self) -> &'static str { self.name.split_once(" (").map_or("", |n| n.1.trim_end_matches(')')) }
}
pub fn find(code: &str) -> Option<&'static Lang> { LANGS.iter().find(|l| l.code == code) }

pub static MODELS: [Model; 37] = [
    Model { name: "en-ru-uk.tzf", size: 33400935, git: "b3c9fc7d8f0270eaeae847dfb85d43e81450308f" },
    Model { name: "en-es-it-pt.tzf", size: 32201841, git: "fa7fd4dd5521159511303a93b307cef17dfbd7b7" },
    Model { name: "uz.tzf", size: 34192850, git: "c401f86636f691edb358866ac1deafed68cc812f" },
    Model { name: "fa.tzf", size: 35815700, git: "548616f1c77cf1bc24e23b851b1d4f83310f2871" },
    Model { name: "en-km.tzf", size: 30127841, git: "d27d2c9df9ecf6fdb60a7a4f5a08e22a402c2264" },
    Model { name: "ar.tzf", size: 31288207, git: "e5b5af55e1ffcb6a8810ac80c3f84070c519e02d" },
    Model { name: "id-ms.tzf", size: 31307751, git: "e62b09365ba24bfeb475a8704dd6c37104669bf6" },
    Model { name: "fr-de.tzf", size: 32274593, git: "12ade73014b8d33d2b7b12fa23b8e8fd5e9180e0" },
    Model { name: "zh.tzf", size: 37248441, git: "ba43ae0609a817720c61a403bf7f7dd3039740b4" },
    Model { name: "tr-az.tzf", size: 31313514, git: "1aaa2c366bd33dc6d269f126d5704a2b4aecc2c7" },
    Model { name: "hi-mr-ur.tzf", size: 31845599, git: "27176a4e7ca0cb5f1b4fe709a5c60c257c372aeb" },
    Model { name: "pl-cs-sk.tzf", size: 31813790, git: "793fdfaa21522e330f0e2d62b8bd8154be4d40df" },
    Model { name: "bg-sr-hr-bs-sl-mk.tzf", size: 36792926, git: "b9ac452fb4267758da0232cb4420d6fa2fa7e804" },
    Model { name: "ko.tzf", size: 37771646, git: "f9bdfb76ffc02fc10a2ae16b1b759f62f5679b08" },
    Model { name: "vi.tzf", size: 36794081, git: "eeb9ddeb0ea627bf6e808eb1381d3c5a2d6fd790" },
    Model { name: "nl-sv-no-da-is-af.tzf", size: 38278216, git: "3899856af968762647f00c6d296a93497e87b93b" },
    Model { name: "ja.tzf", size: 38764152, git: "72c82e4d2acc91d8a00adabec8f50d2e7c1266e4" },
    Model { name: "he.tzf", size: 37799563, git: "31950e1a4d12af7f8964f91aefaf7d0b8449eb45" },
    Model { name: "kk-ky.tzf", size: 37766871, git: "2c7ee4f5d434a94861f4b47bc2fa406a59605ee1" },
    Model { name: "th-lo.tzf", size: 36804890, git: "63c26a1290c918b402e7cb198f3a9e934bc73ff5" },
    Model { name: "my.tzf", size: 35838550, git: "43675ed1906ef782fd3e6638925d9512b7a50d9a" },
    Model { name: "gu-bn-pa-si-or-as.tzf", size: 38290793, git: "55dd275c1bdfaf5ed1d01f5681bac8d145a0c1f2" },
    Model { name: "ta-te-kn-ml.tzf", size: 38749394, git: "023013fca051f4992c716fc187a42eb3ffd15deb" },
    Model { name: "hu-fi-et.tzf", size: 37774766, git: "06470ed242f8447ce4fbd9ff5474ab6a1bc18161" },
    Model { name: "ro-sq.tzf", size: 36809390, git: "46092b338d97dc2892daa5025f33ea5ce5cccf6c" },
    Model { name: "el.tzf", size: 35845004, git: "5818dac493899ecc51719473660717419e3ff072" },
    Model { name: "ka-hy.tzf", size: 36813389, git: "912d07579523bce90740b97f6c34507873ecd3dd" },
    Model { name: "yue.tzf", size: 39728127, git: "072482a3ba57013df0d1028769ff7af8dfa1e42d" },
    Model { name: "lt-lv.tzf", size: 36807639, git: "86b59bf69fd4cba0d93dbf651f8c6f20320f57d8" },
    Model { name: "ku.tzf", size: 36787172, git: "de6b8d4792a4e1aaaba0ccf8cc228ff0fa72f65a" },
    Model { name: "tt-ba.tzf", size: 37754690, git: "a1416247f9cfb009222f5ae4fe6ee2463b132fdb" },
    Model { name: "mn.tzf", size: 36715471, git: "a41a44c3da359041fa0ba9e0a9220cd4bd11a799" },
    Model { name: "tg.tzf", size: 36742404, git: "4890e8659d226ac50c34392eb592f522c1387aa7" },
    Model { name: "tk.tzf", size: 36778359, git: "4747052681da3087fc354083ac8924fad98e2e24" },
    Model { name: "am.tzf", size: 36730123, git: "16a7dd25be899759c681947841406842d7687f32" },
    Model { name: "be.tzf", size: 36771925, git: "4511fad2161cfce94c09f848f9a7ce9930f0c2af" },
    Model { name: "bn.tzf", size: 35834382, git: "ee34ebaeaf5d2688142e9a1fb9daab21744f19a0" },
];

/// By name; the kinds of a language stand together, the one to begin with first.
pub static LANGS: [Lang; 94] = [
    Lang { code: "af", name: "Afrikaans", model: &MODELS[15] },
    Lang { code: "sq", name: "Albanian", model: &MODELS[24] },
    Lang { code: "am", name: "Amharic", model: &MODELS[34] },
    Lang { code: "ar-MA", name: "Arabic (Morocco)", model: &MODELS[5] },
    Lang { code: "ar-DZ", name: "Arabic (Algeria)", model: &MODELS[5] },
    Lang { code: "ar-TN", name: "Arabic (Tunisia)", model: &MODELS[5] },
    Lang { code: "ar-LY", name: "Arabic (Libya)", model: &MODELS[5] },
    Lang { code: "ar-MR", name: "Arabic (Mauritania)", model: &MODELS[5] },
    Lang { code: "ar-EG", name: "Arabic (Egypt)", model: &MODELS[5] },
    Lang { code: "ar-SD", name: "Arabic (Sudan)", model: &MODELS[5] },
    Lang { code: "ar-Levant", name: "Arabic (Levant)", model: &MODELS[5] },
    Lang { code: "ar-IQ", name: "Arabic (Iraq)", model: &MODELS[5] },
    Lang { code: "ar-Gulf", name: "Arabic (Gulf)", model: &MODELS[5] },
    Lang { code: "ar-YE", name: "Arabic (Yemen)", model: &MODELS[5] },
    Lang { code: "ar", name: "Arabic (Standard)", model: &MODELS[5] },
    Lang { code: "hy", name: "Armenian", model: &MODELS[26] },
    Lang { code: "as", name: "Assamese", model: &MODELS[21] },
    Lang { code: "az", name: "Azerbaijani", model: &MODELS[9] },
    Lang { code: "ba", name: "Bashkir", model: &MODELS[30] },
    Lang { code: "be", name: "Belarusian", model: &MODELS[35] },
    Lang { code: "bn", name: "Bengali", model: &MODELS[36] },
    Lang { code: "bs", name: "Bosnian", model: &MODELS[12] },
    Lang { code: "bg", name: "Bulgarian", model: &MODELS[12] },
    Lang { code: "my", name: "Burmese", model: &MODELS[20] },
    Lang { code: "yue", name: "Cantonese", model: &MODELS[27] },
    Lang { code: "zh-Hans", name: "Chinese (Simplified)", model: &MODELS[8] },
    Lang { code: "zh-Hant", name: "Chinese (Traditional)", model: &MODELS[8] },
    Lang { code: "hr", name: "Croatian", model: &MODELS[12] },
    Lang { code: "cs", name: "Czech", model: &MODELS[11] },
    Lang { code: "da", name: "Danish", model: &MODELS[15] },
    Lang { code: "nl", name: "Dutch", model: &MODELS[15] },
    Lang { code: "en", name: "English", model: &MODELS[0] },
    Lang { code: "et", name: "Estonian", model: &MODELS[23] },
    Lang { code: "fi", name: "Finnish", model: &MODELS[23] },
    Lang { code: "fr", name: "French", model: &MODELS[7] },
    Lang { code: "ka", name: "Georgian", model: &MODELS[26] },
    Lang { code: "de", name: "German", model: &MODELS[7] },
    Lang { code: "el", name: "Greek", model: &MODELS[25] },
    Lang { code: "gu", name: "Gujarati", model: &MODELS[21] },
    Lang { code: "he", name: "Hebrew", model: &MODELS[17] },
    Lang { code: "hi", name: "Hindi (English words in Latin)", model: &MODELS[10] },
    Lang { code: "hi-Deva", name: "Hindi (Devanagari only)", model: &MODELS[10] },
    Lang { code: "hu", name: "Hungarian", model: &MODELS[23] },
    Lang { code: "is", name: "Icelandic", model: &MODELS[15] },
    Lang { code: "id", name: "Indonesian", model: &MODELS[6] },
    Lang { code: "it", name: "Italian", model: &MODELS[1] },
    Lang { code: "ja", name: "Japanese (Kanji and kana)", model: &MODELS[16] },
    Lang { code: "ja-Hira", name: "Japanese (Hiragana)", model: &MODELS[16] },
    Lang { code: "ja-Kana", name: "Japanese (Katakana)", model: &MODELS[16] },
    Lang { code: "kn", name: "Kannada", model: &MODELS[22] },
    Lang { code: "kk", name: "Kazakh", model: &MODELS[18] },
    Lang { code: "km", name: "Khmer", model: &MODELS[4] },
    Lang { code: "ko", name: "Korean", model: &MODELS[13] },
    Lang { code: "ku-Kurmanji", name: "Kurdish (Kurmanji)", model: &MODELS[29] },
    Lang { code: "ku-Sorani", name: "Kurdish (Sorani)", model: &MODELS[29] },
    Lang { code: "ky", name: "Kyrgyz", model: &MODELS[18] },
    Lang { code: "lo", name: "Lao", model: &MODELS[19] },
    Lang { code: "lv", name: "Latvian", model: &MODELS[28] },
    Lang { code: "lt", name: "Lithuanian", model: &MODELS[28] },
    Lang { code: "mk", name: "Macedonian", model: &MODELS[12] },
    Lang { code: "ms", name: "Malay", model: &MODELS[6] },
    Lang { code: "ml", name: "Malayalam", model: &MODELS[22] },
    Lang { code: "mr", name: "Marathi (English words in Latin)", model: &MODELS[10] },
    Lang { code: "mr-Deva", name: "Marathi (Devanagari only)", model: &MODELS[10] },
    Lang { code: "mn", name: "Mongolian", model: &MODELS[31] },
    Lang { code: "no-Bokmål", name: "Norwegian (Bokmål)", model: &MODELS[15] },
    Lang { code: "no-Nynorsk", name: "Norwegian (Nynorsk)", model: &MODELS[15] },
    Lang { code: "or", name: "Odia", model: &MODELS[21] },
    Lang { code: "fa", name: "Persian", model: &MODELS[3] },
    Lang { code: "pl", name: "Polish", model: &MODELS[11] },
    Lang { code: "pt", name: "Portuguese", model: &MODELS[1] },
    Lang { code: "pa", name: "Punjabi", model: &MODELS[21] },
    Lang { code: "ro", name: "Romanian", model: &MODELS[24] },
    Lang { code: "ru", name: "Russian", model: &MODELS[0] },
    Lang { code: "sr", name: "Serbian (Cyrillic)", model: &MODELS[12] },
    Lang { code: "sr_latn", name: "Serbian (Latin)", model: &MODELS[12] },
    Lang { code: "si", name: "Sinhala", model: &MODELS[21] },
    Lang { code: "sk", name: "Slovak", model: &MODELS[11] },
    Lang { code: "sl", name: "Slovenian", model: &MODELS[12] },
    Lang { code: "es", name: "Spanish", model: &MODELS[1] },
    Lang { code: "sv", name: "Swedish", model: &MODELS[15] },
    Lang { code: "tg", name: "Tajik", model: &MODELS[32] },
    Lang { code: "ta", name: "Tamil", model: &MODELS[22] },
    Lang { code: "tt", name: "Tatar", model: &MODELS[30] },
    Lang { code: "te", name: "Telugu", model: &MODELS[22] },
    Lang { code: "th", name: "Thai", model: &MODELS[19] },
    Lang { code: "tr", name: "Turkish", model: &MODELS[9] },
    Lang { code: "tk", name: "Turkmen", model: &MODELS[33] },
    Lang { code: "uk", name: "Ukrainian", model: &MODELS[0] },
    Lang { code: "ur", name: "Urdu", model: &MODELS[10] },
    Lang { code: "uz-Latn", name: "Uzbek (Latin)", model: &MODELS[2] },
    Lang { code: "uz-Cyrl", name: "Uzbek (Cyrillic)", model: &MODELS[2] },
    Lang { code: "uz-Latin-Russian", name: "Uzbek (Latin, with Russian)", model: &MODELS[2] },
    Lang { code: "vi", name: "Vietnamese", model: &MODELS[14] },
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_list_is_in_order_and_has_no_language_twice() {
        assert!(LANGS.is_sorted_by_key(|l| l.language()));
        for (i, l) in LANGS.iter().enumerate() {
            assert!(LANGS[..i].iter().all(|o| o.code != l.code && o.name != l.name), "{l:?}");
            assert_eq!(l.kind().is_empty(), LANGS.iter().filter(|o| o.language() == l.language()).count() == 1, "{l:?}");
        }
        assert!(MODELS.iter().all(|m| m.git.len() == 40 && LANGS.iter().any(|l| std::ptr::eq(l.model, m))));
        assert_eq!((find("ar-MA").unwrap().language(), find("ar-MA").unwrap().kind()), ("Arabic", "Morocco"));
    }
}
