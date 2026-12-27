//! Original Gauss phrase sequences and input hints; no upstream dictionaries.
use super::{bad_pack, physical, LanguageEngine, Pack};
use std::{collections::BTreeMap, io};

#[derive(Clone, Copy, Debug)]
pub struct Locale {
    pub id: &'static str,
    pub language: &'static str,
    pub layout: &'static str,
    pub input: &'static str,
    pub rtl: bool,
    phrases: &'static str,
}

macro_rules! locales {
 ($(($id:literal,$lang:literal,$layout:literal,$input:literal,$rtl:literal,$phrases:literal)),+ $(,)?) => {
 pub fn catalogue()-> &'static [Locale] {
 &[$(Locale{id:$id,language:$lang,layout:$layout,input:$input,rtl:$rtl,phrases:$phrases}),+]
 }
 }
}

// A slash terminates a phrase; a colon supplies a normalized key trace.
locales![
("ar","ar","arabic","latin-hint",true,"مرحبا:marhaba بالعالم:bilalam/صباح:sabah الخير:alkhayr/شكرا:shukran جزيلا:jazeelan/إلى:ila اللقاء:alliqa/مساء:masaa الخير:alkhayr"),
("az","az","qwerty","latin",false,"sabahınız:sabahiniz xeyir/çox:cox sağ:sag ol/yaxşı:yaxsi gün:gun/salam dünya:dunya"),
("be","be","cyrillic","latin-hint",false,"добры:dobry дзень:dzen/добрай:dobray раніцы:ranitsy/прывітанне:pryvitanne свет:svet/вялікі:vyaliki дзякуй:dzyakuy"),
("bg","bg","phonetic","latin-hint",false,"добро:dobro утро:utro/добър:dobar ден:den/лека:leka нощ:nosht/много:mnogo благодаря:blagodarya"),
("bs","bs","qwertz","latin",false,"dobro jutro/dobar dan/laku noć:noc/hvala puno/vidimo se sutra"),
("ca","ca","qwerty","latin",false,"bon dia/bona nit/moltes gràcies/gràcies per venir/fins demà"),
("chewing","zh-Hant","zhuyin","bopomofo",false,"你好:ㄋㄧㄏㄠ 世界:ㄕㄐㄧㄝ/早上:ㄗㄠㄕㄤ 好:ㄏㄠ/謝謝:ㄒㄧㄝㄒㄧㄝ 你:ㄋㄧ/明天:ㄇㄧㄥㄊㄧㄢ 見:ㄐㄧㄢ"),
("cs","cs","qwertz","latin",false,"dobrý:dobry den/dobré ráno/dobrou noc/moc děkuji:dekuji/na shledanou"),
("da","da","qwerty","latin",false,"god morgen/god aften/mange tak/vi ses i morgen"),
("de","de","qwertz","latin",false,"guten morgen/guten tag/bis morgen/herzlichen dank/liebe grüße:grusse"),
("el","el","greek","latin-hint",false,"καλημέρα:kalimera κόσμε:kosme/ευχαριστώ:efcharisto πολύ:poly/καλό:kalo βράδυ:vrady/τα:ta λέμε:leme αύριο:avrio"),
("en","en","qwerty","latin",false,"hello world/good morning/thank you/open the keyboard/keyboard settings"),
("en@dv","en-US","dvorak","latin",false,"hello world/good morning/thank you/open the keyboard/keyboard settings"),
("eo","eo","qwerty","latin",false,"bonan matenon/saluton mondo/multan dankon/ĝis:gxis la revido"),
("es","es","qwerty","latin",false,"buenos días/buenas noches/muchas gracias/hasta mañana"),
("fa","fa","persian","latin-hint",true,"سلام:salam دنیا:donya/صبح:sobh بخیر:bekheir/شب:shab خوش:khosh/خیلی:kheyli ممنون:mamnun"),
("fi","fi","qwerty","latin",false,"hyvää huomenta/hyvää iltaa/kiitos paljon/nähdään huomenna/hei maailma"),
("fr","fr","azerty","latin",false,"bonjour tout le monde/bonne journée/merci beaucoup/à demain"),
("fr-ch","fr-CH","qwertz","latin",false,"bonjour tout le monde/bonne journée/merci beaucoup/à demain"),
("gd","gd","qwerty","latin",false,"madainn mhath/oidhche mhath/tapadh leat/ciamar a tha thu"),
("he","he","hebrew","latin-hint",true,"שלום:shalom עולם:olam/תודה:toda רבה:raba/בוקר:boker טוב:tov/לילה:layla טוב:tov"),
("hr","hr","qwertz","latin",false,"dobar dan/dobro jutro/laku noć:noc/hvala lijepa/vidimo se sutra"),
("hu","hu","qwertz","latin",false,"jó reggelt/szép napot/köszönöm szépen/jó éjszakát/viszont látásra"),
("is","is","qwerty","latin",false,"góðan:godan dag/góða:goda nótt/takk fyrir/sjáumst á morgun"),
("it","it","qwerty","latin",false,"buona sera/buon giorno/grazie mille/a domani/ciao mondo"),
("ja","ja","jis","romaji",false,"こんにちは:konnichiwa 世界:sekai/おはよう:ohayou ございます:gozaimasu/ありがとう:arigatou ございます:gozaimasu/また:mata 明日:ashita"),
("ko","ko","dubeolsik","jamo",false,"안녕 세계/좋은 아침/오늘은 학교에서 만나요/내일 또 봐요"),
("lt","lt","qwerty","latin",false,"labas rytas/laba diena/geros nakties/labai ačiū:aciu/iki rytojaus"),
("lv","lv","qwerty","latin",false,"labu rītu:ritu/labdien pasaule/liels paldies/uz redzēšanos:redzesanos"),
("mk","mk","cyrillic","latin-hint",false,"добро:dobro утро:utro/добар:dobar ден:den/лека:leka ноќ:nok/многу:mnogu благодарам:blagodaram"),
("nb","nb","qwerty","latin",false,"god morgen/god natt/tusen takk/vi ses i morgen"),
("nl","nl","qwerty","latin",false,"goede morgen/hallo wereld/dank je wel/tot morgen/fijne dag"),
("pinyin","zh-Hans","qwerty","pinyin",false,"你好:nihao 世界:shijie/早上:zaoshang 好:hao/谢谢:xiexie 你:ni/明天:mingtian 见:jian"),
("pl","pl","qwerty","latin",false,"dzień:dzien dobry/dobry wieczór/dziękuję:dziekuje bardzo/do jutra"),
("pt","pt","qwerty","latin",false,"bom dia/boa noite/muito obrigado/até amanhã:amanha/olá mundo"),
("ro","ro","qwerty","latin",false,"bună:buna ziua/noapte bună:buna/mulțumesc:multumesc mult/la revedere"),
("ru","ru","jcuken","cyrillic",false,"доброе утро/привет мир/спасибо большое/добрый вечер"),
("sl","sl","qwertz","latin",false,"dobro jutro/dober dan/lahko noč:noc/najlepša:najlepsa hvala"),
("sr","sr-Cyrl","cyrillic","latin-hint",false,"добро:dobro јутро:jutro/добар:dobar дан:dan/лаку:laku ноћ:noc/хвала:hvala пуно:puno"),
("sv","sv","qwerty","latin",false,"god morgon/god kväll/tack så:sa mycket/vi ses i morgon"),
("th","th","kedmanee","latin-hint",false,"สวัสดี:sawatdi ครับ:khrap/ขอบคุณ:khopkhun มาก:mak/เจอ:choe กัน:kan พรุ่งนี้:phrungni/ฝัน:fan ดี:di"),
("tr","tr","qwerty","latin",false,"günaydın:gunaydin dünya/iyi akşamlar:aksamlar/çok teşekkürler:tesekkurler/yarın:yarin görüşürüz:gorusuruz"),
("uk","uk","cyrillic","latin-hint",false,"доброго:dobroho ранку:ranku/добрий:dobryi день:den/щиро:shchyro дякую:diakuiu/до:do зустрічі:zustrichi"),
];

impl Locale {
    pub(super) fn pack(&self) -> Pack {
        let mut pack = Pack {
            language: self.language.into(),
            words: BTreeMap::new(),
            keys: BTreeMap::new(),
            bigrams: BTreeMap::new(),
        };
        for phrase in self.phrases.split('/') {
            let mut previous = None;
            for token in phrase.split_whitespace() {
                let (word, key) = token
                    .split_once(':')
                    .map(|(w, k)| (w, k.to_owned()))
                    .unwrap_or_else(|| (token, physical(token)));
                *pack.words.entry(word.into()).or_default() += 1;
                pack.keys.insert(word.into(), key);
                if let Some(prev) = previous {
                    *pack
                        .bigrams
                        .entry(prev)
                        .or_default()
                        .entry(word.into())
                        .or_default() += 1;
                }
                previous = Some(word.to_owned());
            }
        }
        pack
    }
}
fn find(id: &str) -> io::Result<&'static Locale> {
    catalogue().iter().find(|l| l.id == id).ok_or_else(bad_pack)
}

pub fn export_builtin(id: &str) -> io::Result<Vec<u8>> {
    serde_json::to_vec(&find(id)?.pack()).map_err(io::Error::other)
}

impl LanguageEngine {
    pub fn install_builtin(&mut self, id: &str) -> io::Result<()> {
        self.import(&export_builtin(id)?[..])
    }
}
