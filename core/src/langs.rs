//! Every language there is a speech model for, and where the models come from. A model file holds one or a few languages.

/// The commit of TinyASR whose models these are; the code in `vendor/tinyasr` is newer, see its README.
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
pub struct Lang { pub code: &'static str, pub name: &'static str, /// The same in the language itself.
    pub own: &'static str, pub model: &'static Model }
impl Lang {
    pub fn language(&self) -> &'static str { self.name.split(" (").next().unwrap_or(self.name) }
    /// The same two in the language itself.
    pub fn own_language(&self) -> &'static str { self.own.split(" (").next().unwrap_or(self.own) }
    pub fn own_kind(&self) -> &'static str { self.own.split_once(" (").map_or("", |n| n.1.trim_end_matches(')')) }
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
    Lang { code: "af", name: "Afrikaans", own: "Afrikaans", model: &MODELS[15] },
    Lang { code: "sq", name: "Albanian", own: "Shqip", model: &MODELS[24] },
    Lang { code: "am", name: "Amharic", own: "አማርኛ", model: &MODELS[34] },
    Lang { code: "ar-MA", name: "Arabic (Morocco)", own: "العربية (المغرب)", model: &MODELS[5] },
    Lang { code: "ar-DZ", name: "Arabic (Algeria)", own: "العربية (الجزائر)", model: &MODELS[5] },
    Lang { code: "ar-TN", name: "Arabic (Tunisia)", own: "العربية (تونس)", model: &MODELS[5] },
    Lang { code: "ar-LY", name: "Arabic (Libya)", own: "العربية (ليبيا)", model: &MODELS[5] },
    Lang { code: "ar-MR", name: "Arabic (Mauritania)", own: "العربية (موريتانيا)", model: &MODELS[5] },
    Lang { code: "ar-EG", name: "Arabic (Egypt)", own: "العربية (مصر)", model: &MODELS[5] },
    Lang { code: "ar-SD", name: "Arabic (Sudan)", own: "العربية (السودان)", model: &MODELS[5] },
    Lang { code: "ar-Levantine", name: "Arabic (Levant)", own: "العربية (الشام)", model: &MODELS[5] },
    Lang { code: "ar-IQ", name: "Arabic (Iraq)", own: "العربية (العراق)", model: &MODELS[5] },
    Lang { code: "ar-Gulf", name: "Arabic (Gulf)", own: "العربية (الخليج)", model: &MODELS[5] },
    Lang { code: "ar-YE", name: "Arabic (Yemen)", own: "العربية (اليمن)", model: &MODELS[5] },
    Lang { code: "ar", name: "Arabic (Standard)", own: "العربية (الفصحى)", model: &MODELS[5] },
    Lang { code: "hy", name: "Armenian", own: "Հայերեն", model: &MODELS[26] },
    Lang { code: "as", name: "Assamese", own: "অসমীয়া", model: &MODELS[21] },
    Lang { code: "az", name: "Azerbaijani", own: "Azərbaycanca", model: &MODELS[9] },
    Lang { code: "ba", name: "Bashkir", own: "Башҡортса", model: &MODELS[30] },
    Lang { code: "be", name: "Belarusian", own: "Беларуская", model: &MODELS[35] },
    Lang { code: "bn", name: "Bengali", own: "বাংলা", model: &MODELS[36] },
    Lang { code: "bs", name: "Bosnian", own: "Bosanski", model: &MODELS[12] },
    Lang { code: "bg", name: "Bulgarian", own: "Български", model: &MODELS[12] },
    Lang { code: "my", name: "Burmese", own: "မြန်မာ", model: &MODELS[20] },
    Lang { code: "yue", name: "Cantonese", own: "粵語", model: &MODELS[27] },
    Lang { code: "zh-Hans", name: "Chinese (Simplified)", own: "中文 (简体)", model: &MODELS[8] },
    Lang { code: "zh-Hant", name: "Chinese (Traditional)", own: "中文 (繁體)", model: &MODELS[8] },
    Lang { code: "hr", name: "Croatian", own: "Hrvatski", model: &MODELS[12] },
    Lang { code: "cs", name: "Czech", own: "Čeština", model: &MODELS[11] },
    Lang { code: "da", name: "Danish", own: "Dansk", model: &MODELS[15] },
    Lang { code: "nl", name: "Dutch", own: "Nederlands", model: &MODELS[15] },
    Lang { code: "en", name: "English", own: "English", model: &MODELS[0] },
    Lang { code: "et", name: "Estonian", own: "Eesti", model: &MODELS[23] },
    Lang { code: "fi", name: "Finnish", own: "Suomi", model: &MODELS[23] },
    Lang { code: "fr", name: "French", own: "Français", model: &MODELS[7] },
    Lang { code: "ka", name: "Georgian", own: "ქართული", model: &MODELS[26] },
    Lang { code: "de", name: "German", own: "Deutsch", model: &MODELS[7] },
    Lang { code: "el", name: "Greek", own: "Ελληνικά", model: &MODELS[25] },
    Lang { code: "gu", name: "Gujarati", own: "ગુજરાતી", model: &MODELS[21] },
    Lang { code: "he", name: "Hebrew", own: "עברית", model: &MODELS[17] },
    Lang { code: "hi", name: "Hindi (English words in Latin)", own: "हिन्दी (English words in Latin)", model: &MODELS[10] },
    Lang { code: "hi-Deva", name: "Hindi (Devanagari only)", own: "हिन्दी (केवल देवनागरी)", model: &MODELS[10] },
    Lang { code: "hu", name: "Hungarian", own: "Magyar", model: &MODELS[23] },
    Lang { code: "is", name: "Icelandic", own: "Íslenska", model: &MODELS[15] },
    Lang { code: "id", name: "Indonesian", own: "Bahasa Indonesia", model: &MODELS[6] },
    Lang { code: "it", name: "Italian", own: "Italiano", model: &MODELS[1] },
    Lang { code: "ja", name: "Japanese (Kanji and kana)", own: "日本語 (漢字かな)", model: &MODELS[16] },
    Lang { code: "ja-Hira", name: "Japanese (Hiragana)", own: "日本語 (ひらがな)", model: &MODELS[16] },
    Lang { code: "ja-Kana", name: "Japanese (Katakana)", own: "日本語 (カタカナ)", model: &MODELS[16] },
    Lang { code: "kn", name: "Kannada", own: "ಕನ್ನಡ", model: &MODELS[22] },
    Lang { code: "kk", name: "Kazakh", own: "Қазақша", model: &MODELS[18] },
    Lang { code: "km", name: "Khmer", own: "ខ្មែរ", model: &MODELS[4] },
    Lang { code: "ko", name: "Korean", own: "한국어", model: &MODELS[13] },
    Lang { code: "ku-Kurmanji", name: "Kurdish (Kurmanji)", own: "Kurdî (Kurmancî)", model: &MODELS[29] },
    Lang { code: "ku-Sorani", name: "Kurdish (Sorani)", own: "کوردی (سۆرانی)", model: &MODELS[29] },
    Lang { code: "ky", name: "Kyrgyz", own: "Кыргызча", model: &MODELS[18] },
    Lang { code: "lo", name: "Lao", own: "ລາວ", model: &MODELS[19] },
    Lang { code: "lv", name: "Latvian", own: "Latviešu", model: &MODELS[28] },
    Lang { code: "lt", name: "Lithuanian", own: "Lietuvių", model: &MODELS[28] },
    Lang { code: "mk", name: "Macedonian", own: "Македонски", model: &MODELS[12] },
    Lang { code: "ms", name: "Malay", own: "Bahasa Melayu", model: &MODELS[6] },
    Lang { code: "ml", name: "Malayalam", own: "മലയാളം", model: &MODELS[22] },
    Lang { code: "mr", name: "Marathi (English words in Latin)", own: "मराठी (English words in Latin)", model: &MODELS[10] },
    Lang { code: "mr-Deva", name: "Marathi (Devanagari only)", own: "मराठी (फक्त देवनागरी)", model: &MODELS[10] },
    Lang { code: "mn", name: "Mongolian", own: "Монгол", model: &MODELS[31] },
    Lang { code: "no-Bokmål", name: "Norwegian (Bokmål)", own: "Norsk (Bokmål)", model: &MODELS[15] },
    Lang { code: "no-Nynorsk", name: "Norwegian (Nynorsk)", own: "Norsk (Nynorsk)", model: &MODELS[15] },
    Lang { code: "or", name: "Odia", own: "ଓଡ଼ିଆ", model: &MODELS[21] },
    Lang { code: "fa", name: "Persian", own: "فارسی", model: &MODELS[3] },
    Lang { code: "pl", name: "Polish", own: "Polski", model: &MODELS[11] },
    Lang { code: "pt", name: "Portuguese", own: "Português", model: &MODELS[1] },
    Lang { code: "pa", name: "Punjabi", own: "ਪੰਜਾਬੀ", model: &MODELS[21] },
    Lang { code: "ro", name: "Romanian", own: "Română", model: &MODELS[24] },
    Lang { code: "ru", name: "Russian", own: "Русский", model: &MODELS[0] },
    Lang { code: "sr", name: "Serbian (Cyrillic)", own: "Српски (ћирилица)", model: &MODELS[12] },
    Lang { code: "sr_latn", name: "Serbian (Latin)", own: "Srpski (latinica)", model: &MODELS[12] },
    Lang { code: "si", name: "Sinhala", own: "සිංහල", model: &MODELS[21] },
    Lang { code: "sk", name: "Slovak", own: "Slovenčina", model: &MODELS[11] },
    Lang { code: "sl", name: "Slovenian", own: "Slovenščina", model: &MODELS[12] },
    Lang { code: "es", name: "Spanish", own: "Español", model: &MODELS[1] },
    Lang { code: "sv", name: "Swedish", own: "Svenska", model: &MODELS[15] },
    Lang { code: "tg", name: "Tajik", own: "Тоҷикӣ", model: &MODELS[32] },
    Lang { code: "ta", name: "Tamil", own: "தமிழ்", model: &MODELS[22] },
    Lang { code: "tt", name: "Tatar", own: "Татарча", model: &MODELS[30] },
    Lang { code: "te", name: "Telugu", own: "తెలుగు", model: &MODELS[22] },
    Lang { code: "th", name: "Thai", own: "ไทย", model: &MODELS[19] },
    Lang { code: "tr", name: "Turkish", own: "Türkçe", model: &MODELS[9] },
    Lang { code: "tk", name: "Turkmen", own: "Türkmençe", model: &MODELS[33] },
    Lang { code: "uk", name: "Ukrainian", own: "Українська", model: &MODELS[0] },
    Lang { code: "ur", name: "Urdu", own: "اردو", model: &MODELS[10] },
    Lang { code: "uz-Latn", name: "Uzbek (Latin)", own: "O‘zbek (Lotin)", model: &MODELS[2] },
    Lang { code: "uz-Cyrl", name: "Uzbek (Cyrillic)", own: "O‘zbek (Кирилл)", model: &MODELS[2] },
    Lang { code: "uz-Latin-Russian", name: "Uzbek (Latin, with Russian)", own: "O‘zbek (Lotin, ruscha bilan)", model: &MODELS[2] },
    Lang { code: "vi", name: "Vietnamese", own: "Tiếng Việt", model: &MODELS[14] },
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_list_is_in_order_and_has_no_language_twice() {
        assert!(LANGS.is_sorted_by_key(|l| l.language()));
        for (i, l) in LANGS.iter().enumerate() {
            assert!(LANGS[..i].iter().all(|o| o.code != l.code && o.name != l.name), "{l:?}");
            assert_eq!(l.kind().is_empty(), !l.own.contains(" ("), "{l:?}");
            assert_eq!(l.kind().is_empty(), LANGS.iter().filter(|o| o.language() == l.language()).count() == 1, "{l:?}");
        }
        assert!(MODELS.iter().all(|m| m.git.len() == 40 && LANGS.iter().any(|l| std::ptr::eq(l.model, m))));
        assert_eq!((find("ar-MA").unwrap().language(), find("ar-MA").unwrap().kind()), ("Arabic", "Morocco"));
    }
}
