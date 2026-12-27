//! Interface texts that are not part of [`super::UiStrings`]: labels as constants, and the messages
//! that the session and the adapters produce in English for the CLI and the logs, which the window
//! translates when it shows them ([`localize`]).

use crate::session::UiLanguage;
use std::borrow::Cow;

/// One text in every UI language. `{}` marks a value; every language has the same number of them.
#[derive(Debug, Clone, Copy)]
pub(in crate::gui) struct Phrase([&'static str; UiLanguage::COUNT]);

const fn p(en: &'static str, es: &'static str, ru: &'static str, pt: &'static str) -> Phrase {
    Phrase([en, es, ru, pt])
}

impl Phrase {
    pub(in crate::gui) const fn get(self, lang: UiLanguage) -> &'static str {
        self.0[match lang {
            UiLanguage::En => 0,
            UiLanguage::Es => 1,
            UiLanguage::Ru => 2,
            UiLanguage::PtBr => 3,
        }]
    }

    /// Text in `lang` with its `{}` replaced by `values`, in order.
    pub(in crate::gui) fn fill(
        self,
        lang: UiLanguage,
        values: &[&dyn std::fmt::Display],
    ) -> String {
        fill(self.get(lang), values)
    }
}

fn fill(template: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut values = values.iter();
    let mut parts = template.split("{}");
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        if let Some(value) = values.next() {
            out.push_str(&value.to_string());
        }
        out.push_str(part);
    }
    out
}

// Draft slots
pub(in crate::gui) const NET: Phrase = p("NET", "NETO", "ИТОГ", "SALDO");
pub(in crate::gui) const THREAT: Phrase = p("THREAT", "AMENAZA", "УГРОЗА", "AMEAÇA");
pub(in crate::gui) const CLEAR_SLOT: Phrase = p(
    "Clear hero slot",
    "Vaciar este puesto",
    "Очистить слот",
    "Limpar este slot",
);
pub(in crate::gui) const LOCK: Phrase = p("LOCK", "FIJO", "ФИКС", "FIXO");
pub(in crate::gui) const LOCK_SHORT: Phrase = p("LCK", "FIJ", "ФКС", "FIX");
pub(in crate::gui) const MELEE_LETTER: Phrase = p("M", "M", "Б", "M");
pub(in crate::gui) const RANGED_LETTER: Phrase = p("R", "D", "Д", "D");
pub(in crate::gui) const DISABLE_BADGE: Phrase = p("DIS", "CTRL", "КОНТ", "CTRL");
pub(in crate::gui) const META_STAT: Phrase = p("Meta", "Meta", "Мета", "Meta");
pub(in crate::gui) const COUNTER_STAT: Phrase = p("Cnt", "Cnt", "Кнтр", "Cnt");
pub(in crate::gui) const SYNERGY_STAT: Phrase = p("Syn", "Sin", "Син", "Sin");
pub(in crate::gui) const META_LETTER: Phrase = p("M", "M", "М", "M");
pub(in crate::gui) const COUNTER_LETTER: Phrase = p("C", "C", "К", "C");
pub(in crate::gui) const SYNERGY_LETTER: Phrase = p("S", "S", "С", "S");
pub(in crate::gui) const PICKING: Phrase = p("PICKING", "ELIGIENDO", "ВЫБОР", "ESCOLHENDO");
pub(in crate::gui) const EMPTY: Phrase = p("EMPTY", "VACÍO", "ПУСТО", "VAZIO");
pub(in crate::gui) const CLICK_TO_PICK: Phrase = p(
    "Click to pick...",
    "Clic para elegir...",
    "Выбрать...",
    "Clique para escolher...",
);
pub(in crate::gui) const CLICK_TO_PICK_HERO: Phrase = p(
    "Click to pick hero...",
    "Clic para elegir héroe...",
    "Нажмите, чтобы выбрать...",
    "Clique para escolher herói...",
);
pub(in crate::gui) const SYNCED_WITH: Phrase = p(
    "Synced with Pos {}",
    "Sincronizado con Pos {}",
    "Связано с поз. {}",
    "Sincronizado com Pos {}",
);
pub(in crate::gui) const ALLY: Phrase = p("Ally", "Aliado", "Союзник", "Aliado");
pub(in crate::gui) const ENEMY: Phrase = p("Enemy", "Enemigo", "Враг", "Inimigo");
pub(in crate::gui) const UNKNOWN: Phrase =
    p("Unknown", "Desconocido", "Неизвестно", "Desconhecido");
pub(in crate::gui) const HERO_NAME: Phrase = p("Hero", "Héroe", "Герой", "Herói");

// Midway of Madness event overlay
pub(in crate::gui) const MIDWAY_VIEW: Phrase = p(
    "Midway of Madness event view",
    "Vista del evento Midway of Madness",
    "Режим события Midway of Madness",
    "Modo do evento Midway of Madness",
);
pub(in crate::gui) const MIDWAY_VIEW_HOVER: Phrase = p(
    "The overlay shows four-player lineups, items and skills for the event instead of the 5v5 draft. Pick your team by hand.",
    "El overlay muestra equipos de cuatro, objetos y habilidades del evento en lugar del draft 5v5. Elige tu equipo a mano.",
    "Оверлей показывает составы из четырёх героев, предметы и умения события вместо драфта 5 на 5. Команду выберите вручную.",
    "O overlay mostra equipes de quatro, itens e habilidades do evento em vez do draft 5v5. Escolha sua equipe manualmente.",
);
pub(in crate::gui) const MIDWAY_RATE_HOVER: Phrase = p(
    "Estimated win rate of this team; the event average is {}%. All difficulties together.",
    "Victorias estimadas de este equipo; la media del evento es {}%. Todas las dificultades juntas.",
    "Оценка доли побед этой команды; средняя по событию: {}%. Все сложности вместе.",
    "Vitórias estimadas desta equipe; a média do evento é {}%. Todas as dificuldades juntas.",
);
pub(in crate::gui) const MIDWAY_NEXT: Phrase = p(
    "BEST NEXT HERO",
    "MEJOR SIGUIENTE",
    "КОГО ВЗЯТЬ",
    "MELHOR PRÓXIMO",
);
pub(in crate::gui) const MIDWAY_PICK_FIRST: Phrase = p(
    "Pick a hero to see its items and skills.",
    "Elige un héroe para ver sus objetos y habilidades.",
    "Выберите героя, чтобы увидеть предметы и умения.",
    "Escolha um herói para ver itens e habilidades.",
);
pub(in crate::gui) const MIDWAY_MAX_FIRST: Phrase = p(
    "Max in this order:",
    "Sube en este orden:",
    "Качайте по порядку:",
    "Evolua nesta ordem:",
);
pub(in crate::gui) const MIDWAY_SAMPLE: Phrase = p(
    "From {} winners",
    "De {} ganadores",
    "По {} победителям",
    "De {} vencedores",
);
pub(in crate::gui) const MIDWAY_ITEM_HOVER: Phrase = p(
    "{}: {}% of winners ended with it",
    "{}: {}% de los ganadores terminó con él",
    "{}: было в конце у {}% победителей",
    "{}: {}% dos vencedores terminaram com ele",
);
pub(in crate::gui) const MIDWAY_SHOW_BUILD: Phrase = p(
    "{}: show its items and skills",
    "{}: ver sus objetos y habilidades",
    "{}: показать предметы и умения",
    "{}: ver itens e habilidades",
);
pub(in crate::gui) const MIDWAY_REMOVE: Phrase =
    p("Remove {}", "Quitar {}", "Убрать {}", "Remover {}");

// Oracle card
pub(in crate::gui) const PICKED_OF_TEN: Phrase = p(
    "{} · {} / 10 picked",
    "{} · {} / 10 elegidos",
    "{} · {} / 10 выбрано",
    "{} · {} / 10 escolhidos",
);
pub(in crate::gui) const ALLY_ENEMY_SPLIT: Phrase =
    p("A {} · E {}", "A {} · E {}", "С {} · В {}", "A {} · I {}");
pub(in crate::gui) const PAIRS: Phrase = p(
    "{} / 25 pairs",
    "{} / 25 pares",
    "{} / 25 пар",
    "{} / 25 pares",
);
pub(in crate::gui) const ORDER: Phrase = p("ORDER", "ORDEN", "ПОРЯДОК", "ORDEM");
pub(in crate::gui) const DRAFT_ORDER: Phrase = p(
    "DRAFT ORDER",
    "ORDEN DEL DRAFT",
    "ПОРЯДОК ДРАФТА",
    "ORDEM DO DRAFT",
);
pub(in crate::gui) const TARGET: Phrase =
    p("TARGET · {}", "OBJETIVO · {}", "ЦЕЛЬ · {}", "ALVO · {}");
pub(in crate::gui) const BANS: Phrase = p("BANS", "BANEOS", "БАНЫ", "BANIMENTOS");
pub(in crate::gui) const ADD_BAN: Phrase = p("+ BAN", "+ BANEAR", "+ БАН", "+ BANIR");
pub(in crate::gui) const BEST_PAIR: Phrase = p(
    "is your best pair ({} synergy).",
    "es tu mejor pareja ({} de sinergia).",
    "— ваша лучшая пара (синергия {}).",
    "é sua melhor dupla ({} de sinergia).",
);
pub(in crate::gui) const COUNTERS_YOUR: Phrase = p(
    "counters your Pos {} ({}).",
    "es counter de tu Pos {} ({}).",
    "контрит вашу поз. {} ({}).",
    "é counter da sua Pos {} ({}).",
);
pub(in crate::gui) const ENEMY_SCOUT: Phrase = p(
    "ENEMY SCOUT",
    "PICKS RIVALES",
    "ПИКИ ВРАГА",
    "PICKS INIMIGOS",
);
pub(in crate::gui) const NEUTRAL_WR: Phrase = p(
    "{} · Neutral WR",
    "{} · WR neutral",
    "{} · нейтр. WR",
    "{} · WR neutro",
);
pub(in crate::gui) const SCOUT_TIP: Phrase = p(
    "{} ({})\nProjected Enemy Win: {}% ({})\nClick to assign to Enemy P{}",
    "{} ({})\nVictoria enemiga estimada: {}% ({})\nClic para asignarlo al enemigo P{}",
    "{} ({})\nПрогноз победы врага: {}% ({})\nНажмите, чтобы назначить врагу P{}",
    "{} ({})\nVitória inimiga estimada: {}% ({})\nClique para atribuir ao inimigo P{}",
);
pub(in crate::gui) const PICKING_ALLY: Phrase = p(
    "PICKING ALLY P{}",
    "ELIGIENDO ALIADO P{}",
    "ВЫБОР СОЮЗНИКА P{}",
    "ESCOLHENDO ALIADO P{}",
);
pub(in crate::gui) const PICKING_ENEMY: Phrase = p(
    "PICKING ENEMY P{}",
    "ELIGIENDO ENEMIGO P{}",
    "ВЫБОР ВРАГА P{}",
    "ESCOLHENDO INIMIGO P{}",
);
pub(in crate::gui) const TOGGLE_BAN: Phrase = p(
    "TOGGLE BAN HERO",
    "BANEAR O QUITAR BANEO",
    "БАН: ДОБАВИТЬ / СНЯТЬ",
    "BANIR OU DESBANIR HERÓI",
);
pub(in crate::gui) const TYPE_HERO: Phrase = p(
    "Type hero name & press Enter...",
    "Escribe el héroe y Enter...",
    "Имя героя и Enter...",
    "Digite o herói e Enter...",
);
pub(in crate::gui) const CLOSE_X: Phrase = p("Close ×", "Cerrar ×", "Закрыть ×", "Fechar ×");

// Suggested picks table
pub(in crate::gui) const FILTER: Phrase = p("Filter...", "Filtrar...", "Фильтр...", "Filtrar...");
pub(in crate::gui) const COL_HERO: Phrase = p("HERO", "HÉROE", "ГЕРОЙ", "HERÓI");
pub(in crate::gui) const COL_WIN_SHORT: Phrase = p("WIN%", "VIC%", "ПОБ%", "VIT%");
pub(in crate::gui) const COL_WIN: Phrase = p(
    "PROJECTED WIN",
    "VICTORIA EST.",
    "ПРОГНОЗ ПОБ.",
    "VITÓRIA EST.",
);
pub(in crate::gui) const COL_GAIN: Phrase = p("GAIN", "MEJORA", "ПРИРОСТ", "GANHO");
pub(in crate::gui) const COL_META_SHORT: Phrase = p("META", "META", "МЕТА", "META");
pub(in crate::gui) const COL_META: Phrase = p("META WR", "WR META", "WR МЕТА", "WR META");
pub(in crate::gui) const COL_7D: Phrase = p("7D", "7D", "7Д", "7D");
pub(in crate::gui) const COL_VS: Phrase =
    p("VS ENEMIES", "VS ENEMIGOS", "ПРОТИВ ВРАГОВ", "VS INIMIGOS");
pub(in crate::gui) const COL_CNT_SHORT: Phrase = p("CNT", "CNT", "КНТ", "CNT");
pub(in crate::gui) const COL_CNT: Phrase = p("AVG CNT", "CNT MED.", "СР. КНТ", "CNT MÉD.");
pub(in crate::gui) const COL_SYN_SHORT: Phrase = p("SYN", "SIN", "СИН", "SIN");
pub(in crate::gui) const COL_SYN: Phrase = p("AVG SYN", "SIN. MED.", "СР. СИН", "SIN. MÉD.");
pub(in crate::gui) const COL_COMFORT_SHORT: Phrase = p("CMFT", "CONF", "КМФ", "CONF");
pub(in crate::gui) const COL_COMFORT: Phrase = p("COMFORT", "CONFORT", "КОМФОРТ", "CONFORTO");
pub(in crate::gui) const COL_ACTION: Phrase = p("ACT", "ACC", "ДЕЙ", "AÇÃO");
pub(in crate::gui) const PICK: Phrase = p("PICK", "PICK", "ПИК", "PICK");

// Matrix card
pub(in crate::gui) const AVG: Phrase = p("AVG", "MED", "СР.", "MÉD");
pub(in crate::gui) const EDGE: Phrase = p("EDGE", "VENT.", "ИТОГ", "VANT.");
pub(in crate::gui) const ALLY_SYN: Phrase = p("ALLY SYN", "SIN. AL.", "СИН.", "SIN. AL.");
pub(in crate::gui) const ENEMY_WINS: Phrase = p("Enemy wins", "Gana rival", "Враг", "Inimigo");
pub(in crate::gui) const ALLY_WINS: Phrase = p("Ally wins", "Gana aliado", "Союзник", "Aliado");
pub(in crate::gui) const ANTI_SYNERGY: Phrase = p(
    "Anti-synergy",
    "Antisinergia",
    "Антисинерг.",
    "Antissinergia",
);
pub(in crate::gui) const SYNERGY: Phrase = p("Synergy", "Sinergia", "Синергия", "Sinergia");
pub(in crate::gui) const COUNTER_NOTE: Phrase = p(
    "Cell portrait = matchup winner. Right col = ally avg; bottom row = enemy avg vs team.",
    "Retrato = quién gana el cruce. Columna derecha: media del aliado; fila inferior: media del enemigo.",
    "Портрет — победитель пары. Справа — среднее союзника, снизу — среднее врага.",
    "Retrato = quem vence o confronto. Coluna direita: média do aliado; linha inferior: média do inimigo.",
);
pub(in crate::gui) const SYNERGY_NOTE: Phrase = p(
    "Symmetric ally pairs. Right col = avg synergy with allies; corner = normalized Ally Synergy.",
    "Parejas aliadas. Columna derecha: sinergia media con el equipo; esquina: sinergia aliada normalizada.",
    "Пары союзников. Справа — средняя синергия, в углу — нормированная синергия команды.",
    "Duplas aliadas. Coluna direita: sinergia média com o time; canto: sinergia aliada normalizada.",
);
pub(in crate::gui) const MELEE: Phrase = p("MELEE", "MELÉ", "БЛИЖНИЕ", "MELEE");
pub(in crate::gui) const RANGED: Phrase = p("RANGED", "A DISTANCIA", "ДАЛЬНИЕ", "À DISTÂNCIA");
pub(in crate::gui) const DISABLES: Phrase = p("DISABLES", "CONTROLES", "КОНТРОЛЬ", "CONTROLES");
pub(in crate::gui) const INITIATORS: Phrase =
    p("INITIATORS", "INICIADORES", "ИНИЦИАТОРЫ", "INICIADORES");
pub(in crate::gui) const IDEAL: Phrase = p("{} ideal", "ideal {}", "норма {}", "ideal {}");
pub(in crate::gui) const AVOID_5: Phrase = p("avoid 5", "evita 5", "не 5", "evite 5");
pub(in crate::gui) const RULE: Phrase = p("RULE", "REGLA", "ПРАВИЛО", "REGRA");
pub(in crate::gui) const IMPACT: Phrase = p("IMP", "IMP", "ВЛИЯН.", "IMP");
pub(in crate::gui) const NEXT_PICK: Phrase = p(
    "Next pick (Pos {}): melee -> {}M / {}R · ranged -> {}M / {}R.",
    "Próximo pick (Pos {}): melé -> {}M / {}D · a distancia -> {}M / {}D.",
    "Следующий пик (поз. {}): ближний -> {}Б / {}Д · дальний -> {}Б / {}Д.",
    "Próximo pick (Pos {}): melee -> {}M / {}D · à distância -> {}M / {}D.",
);

// Item build
pub(in crate::gui) const NEXT_ITEM: Phrase = p("NEXT", "SIG.", "ДАЛЕЕ", "PRÓX.");
pub(in crate::gui) const START: Phrase = p("START", "INICIO", "СТАРТ", "INÍCIO");
pub(in crate::gui) const OPTIONAL: Phrase = p("OPT", "OPC", "ОПЦ", "OPC");
pub(in crate::gui) const OPTIONAL_COUNTER: Phrase =
    p("OPT · CNT", "OPC · CNT", "ОПЦ · КНТ", "OPC · CNT");
pub(in crate::gui) const UPGRADE_SHORT: Phrase = p("UPG", "MEJ", "УЛЧ", "MEL");
pub(in crate::gui) const UPGRADE_CHIP: Phrase =
    p("UPG · {}", "MEJORA · {}", "УЛУЧШ. · {}", "MELHORIA · {}");
pub(in crate::gui) const UPGRADE_READY_CHIP: Phrase = p(
    "UPG READY · {}",
    "MEJORA LISTA · {}",
    "УЛУЧШ. ГОТОВО · {}",
    "MELHORIA PRONTA · {}",
);
pub(in crate::gui) const UPGRADE_AVAILABLE_TIP: Phrase = p(
    "Upgrade available ({}) · ~{}m{}",
    "Mejora disponible ({}) · ~{}m{}",
    "Доступно улучшение ({}) · ~{}м{}",
    "Melhoria disponível ({}) · ~{}m{}",
);
pub(in crate::gui) const UPGRADE_TIP: Phrase = p(
    "Upgrade ({}, score {}, ~{}m{})",
    "Mejora ({}, puntuación {}, ~{}m{})",
    "Улучшение ({}, оценка {}, ~{}м{})",
    "Melhoria ({}, pontuação {}, ~{}m{})",
);
pub(in crate::gui) const SWAP_TIP: Phrase = p(
    "Swap into primary slot (score {}, ~{}m{})",
    "Poner como ítem principal (puntuación {}, ~{}m{})",
    "Сделать основным (оценка {}, ~{}м{})",
    "Usar como item principal (pontuação {}, ~{}m{})",
);
pub(in crate::gui) const COUNTER_TAG: Phrase = p("CNT: {}", "CNT: {}", "КОНТР: {}", "CNT: {}");
pub(in crate::gui) const COUNTER_VS: Phrase = p(
    "Counter vs enemy {}",
    "Counter contra {}",
    "Контр против: {}",
    "Counter contra {}",
);
pub(in crate::gui) const PATCH_TABLE: Phrase = p(
    "PATCH {} TABLE (ACTIVE: {})",
    "TABLA DEL PARCHE {} (ACTUAL: {})",
    "ТАБЛИЦА ПАТЧА {} (ТЕКУЩИЙ: {})",
    "TABELA DO PATCH {} (ATUAL: {})",
);
pub(in crate::gui) const OWNED: Phrase = p("OWNED", "COMPRADO", "КУПЛЕНО", "COMPRADO");
pub(in crate::gui) const UPGRADE: Phrase = p("UPGRADE", "MEJORA", "УЛУЧШЕНИЕ", "MELHORIA");
pub(in crate::gui) const UPGRADE_AVAILABLE: Phrase = p(
    "UPGRADE AVAILABLE",
    "MEJORA DISPONIBLE",
    "ДОСТУПНО УЛУЧШЕНИЕ",
    "MELHORIA DISPONÍVEL",
);

// Overlay, top bar and account link
pub(in crate::gui) const TOP_PICKS: Phrase = p(
    "TOP {} PICKS",
    "MEJORES PICKS {}",
    "ЛУЧШИЕ ПИКИ {}",
    "MELHORES PICKS {}",
);
pub(in crate::gui) const NEXT_MONITOR: Phrase = p(
    "Move overlay to next monitor",
    "Mover el overlay al siguiente monitor",
    "Переместить оверлей на другой монитор",
    "Mover o overlay para o próximo monitor",
);
pub(in crate::gui) const OPTIONS_TIP: Phrase = p(
    "Open dev & telemetry options\nGSI · {}\nCapture · {}\n{}",
    "Abrir opciones\nGSI · {}\nCaptura · {}\n{}",
    "Открыть опции\nGSI · {}\nЗахват · {}\n{}",
    "Abrir opções\nGSI · {}\nCaptura · {}\n{}",
);
pub(in crate::gui) const LINK_ID: Phrase =
    p("LINK #{}", "VINCULAR #{}", "ПРИВЯЗАТЬ #{}", "VINCULAR #{}");
pub(in crate::gui) const PENDING_LINK: Phrase = p(
    "STRATZ token has Steam #{} (current explicit: #{})",
    "El token de STRATZ es de Steam #{} (vinculada ahora: #{})",
    "Токен STRATZ от Steam #{} (сейчас привязан #{})",
    "O token do STRATZ é do Steam #{} (vinculada agora: #{})",
);

/// Messages built in English outside the window. Specific patterns go before generic ones: the first
/// that matches wins, and each captured value is translated in turn.
const MESSAGES: &[Phrase] = &[
    // Status line
    p(
        "Click any Ally (P1..P5) or Enemy (P1..P5) slot card, type hero name, and press Enter.",
        "Haz clic en un puesto aliado o enemigo (P1..P5), escribe el héroe y pulsa Enter.",
        "Нажмите на слот союзника или врага (P1..P5), введите имя героя и нажмите Enter.",
        "Clique em um slot aliado ou inimigo (P1..P5), digite o herói e pressione Enter.",
    ),
    p(
        "Loaded Demo 5v5 (Pos 2 Mid picking · 9/10 picked).",
        "Demo 5v5 cargada (elige Pos 2 Mid · 9/10 elegidos).",
        "Загружено демо 5v5 (выбирает поз. 2 Mid · 9/10).",
        "Demo 5v5 carregada (Pos 2 Mid escolhendo · 9/10 escolhidos).",
    ),
    p(
        "Picked {} into Ally P{}.",
        "{} elegido como aliado P{}.",
        "{} — союзник P{}.",
        "{} escolhido como aliado P{}.",
    ),
    p(
        "Picked {} into Enemy P{}.",
        "{} elegido como enemigo P{}.",
        "{} — враг P{}.",
        "{} escolhido como inimigo P{}.",
    ),
    p(
        "Scout assigned {} into Enemy P{}.",
        "{} asignado al enemigo P{}.",
        "{} назначен врагу P{}.",
        "{} atribuído ao inimigo P{}.",
    ),
    p(
        "Toggled ban for {}.",
        "Baneo de {} cambiado.",
        "Бан {} изменён.",
        "Banimento de {} alterado.",
    ),
    p(
        "Cleared Ally P{}.",
        "Aliado P{} vaciado.",
        "Союзник P{} очищен.",
        "Aliado P{} limpo.",
    ),
    p(
        "Cleared Enemy P{}.",
        "Enemigo P{} vaciado.",
        "Враг P{} очищен.",
        "Inimigo P{} limpo.",
    ),
    p(
        "Swapped Ally P{} <-> P{}.",
        "Aliados P{} <-> P{} intercambiados.",
        "Союзники P{} <-> P{} поменялись.",
        "Aliados P{} <-> P{} trocados.",
    ),
    p(
        "Swapped Enemy P{} <-> P{}.",
        "Enemigos P{} <-> P{} intercambiados.",
        "Враги P{} <-> P{} поменялись.",
        "Inimigos P{} <-> P{} trocados.",
    ),
    p(
        "Pass-through hotkey: {}",
        "Atajo de click-through: {}",
        "Клавиша сквозного клика: {}",
        "Atalho de click-through: {}",
    ),
    // Account and STRATZ
    p(
        "Enter a numeric Steam32 or Steam64 ID.",
        "Escribe un ID numérico de Steam32 o Steam64.",
        "Введите числовой Steam32 или Steam64 ID.",
        "Digite um ID numérico Steam32 ou Steam64.",
    ),
    p(
        "Invalid Steam32/Steam64 account ID.",
        "ID de cuenta Steam32/Steam64 no válido.",
        "Неверный Steam32/Steam64 ID.",
        "ID de conta Steam32/Steam64 inválido.",
    ),
    p(
        "Linked Steam32 account #{} (syncing player cache...).",
        "Cuenta Steam32 #{} vinculada (sincronizando tus datos...).",
        "Аккаунт Steam32 #{} привязан (обновление данных...).",
        "Conta Steam32 #{} vinculada (sincronizando seus dados...).",
    ),
    p(
        "Linked Steam32 account #{} from STRATZ.",
        "Cuenta Steam32 #{} vinculada desde STRATZ.",
        "Аккаунт Steam32 #{} привязан через STRATZ.",
        "Conta Steam32 #{} vinculada pelo STRATZ.",
    ),
    p(
        "Linked Steam32 account #{}.",
        "Cuenta Steam32 #{} vinculada.",
        "Аккаунт Steam32 #{} привязан.",
        "Conta Steam32 #{} vinculada.",
    ),
    p(
        "Kept explicit Steam32 account #{}.",
        "Se mantiene la cuenta Steam32 #{}.",
        "Оставлен аккаунт Steam32 #{}.",
        "Conta Steam32 #{} mantida.",
    ),
    p(
        "Account unlinked (neutral 0.0% comfort).",
        "Cuenta desvinculada (confort neutro 0.0%).",
        "Аккаунт отвязан (нейтральный комфорт 0.0%).",
        "Conta desvinculada (conforto neutro 0.0%).",
    ),
    p(
        "Auto account mode: {}.",
        "Cuenta automática: {}.",
        "Автовыбор аккаунта: {}.",
        "Conta automática: {}.",
    ),
    p(
        "Opened stratz.com/api — click Copy on your token; TrueSight is watching clipboard.",
        "Se abrió stratz.com/api: copia tu token y TrueSight lo leerá del portapapeles.",
        "Открыт stratz.com/api — скопируйте токен, TrueSight возьмёт его из буфера обмена.",
        "stratz.com/api aberto: copie seu token e o TrueSight o lerá da área de transferência.",
    ),
    p(
        "STRATZ clipboard watch timed out — use PASTE TOKEN if needed.",
        "Se agotó la espera del token de STRATZ; usa PEGAR TOKEN si lo necesitas.",
        "Время ожидания токена STRATZ истекло — используйте ВСТАВИТЬ ТОКЕН.",
        "Tempo de espera do token STRATZ esgotado; use COLAR TOKEN se precisar.",
    ),
    p(
        "STRATZ token connected ({}d remaining) · Steam #{} pending confirmation",
        "Token de STRATZ conectado (quedan {} d) · Steam #{} por confirmar",
        "Токен STRATZ подключён (осталось {} дн.) · Steam #{} ждёт подтверждения",
        "Token do STRATZ conectado (restam {} d) · Steam #{} a confirmar",
    ),
    p(
        "STRATZ token connected ({}d remaining) · Steam account auto-linked (#{})",
        "Token de STRATZ conectado (quedan {} d) · cuenta Steam vinculada (#{})",
        "Токен STRATZ подключён (осталось {} дн.) · аккаунт Steam привязан (#{})",
        "Token do STRATZ conectado (restam {} d) · conta Steam vinculada (#{})",
    ),
    p(
        "STRATZ token connected ({}d remaining)",
        "Token de STRATZ conectado (quedan {} d)",
        "Токен STRATZ подключён (осталось {} дн.)",
        "Token do STRATZ conectado (restam {} d)",
    ),
    p(
        "Clipboard does not contain a valid STRATZ token — paste manually below.",
        "El portapapeles no tiene un token de STRATZ válido; pégalo abajo.",
        "В буфере обмена нет действительного токена STRATZ — вставьте его ниже.",
        "A área de transferência não tem um token STRATZ válido; cole-o abaixo.",
    ),
    p(
        "Reading STRATZ token from clipboard...",
        "Leyendo el token de STRATZ del portapapeles...",
        "Чтение токена STRATZ из буфера обмена...",
        "Lendo o token STRATZ da área de transferência...",
    ),
    // Database
    p(
        "Syncing OpenDota in background...",
        "Sincronizando OpenDota en segundo plano...",
        "Обновление OpenDota в фоне...",
        "Sincronizando OpenDota em segundo plano...",
    ),
    p(
        "Sync already in progress...",
        "Ya hay una sincronización en curso...",
        "Обновление уже идёт...",
        "Já há uma sincronização em andamento...",
    ),
    p(
        "DB [SYNCING...]",
        "BD [SINCRONIZANDO...]",
        "БД [ОБНОВЛЕНИЕ...]",
        "BD [SINCRONIZANDO...]",
    ),
    p(
        "{} · sync failed",
        "{} · falló la sincronización",
        "{} · ошибка обновления",
        "{} · falha na sincronização",
    ),
    p(
        "{} · reload failed",
        "{} · falló la recarga",
        "{} · ошибка загрузки",
        "{} · falha ao recarregar",
    ),
    p(
        "DB [Meta: {} | {}]",
        "BD [Meta: {} | {}]",
        "БД [Мета: {} | {}]",
        "BD [Meta: {} | {}]",
    ),
    p(
        "Player #{}: {}",
        "Jugador #{}: {}",
        "Игрок #{}: {}",
        "Jogador #{}: {}",
    ),
    p(
        "Player: unlinked",
        "Jugador: sin vincular",
        "Игрок: не привязан",
        "Jogador: não vinculado",
    ),
    p("embedded", "incluida", "встроенная", "embutida"),
    p("{}s ago", "hace {} s", "{} с назад", "há {} s"),
    p("{}m ago", "hace {} min", "{} мин назад", "há {} min"),
    p("{}h ago", "hace {} h", "{} ч назад", "há {} h"),
    p("{}d ago", "hace {} d", "{} дн. назад", "há {} d"),
    p(
        "Sync notice: refreshed cache failed validation (using last valid model)",
        "Aviso: los datos nuevos no son válidos (se usan los últimos válidos)",
        "Новые данные не прошли проверку (используются последние верные)",
        "Aviso: os dados novos não são válidos (usando os últimos válidos)",
    ),
    p(
        "Sync notice: {} (using last valid model)",
        "Aviso de sincronización: {} (se usan los últimos datos válidos)",
        "Обновление: {} (используются последние верные данные)",
        "Aviso de sincronização: {} (usando os últimos dados válidos)",
    ),
    p(
        "Warning: failed to save ui_config.toml ({}); changes apply to this session only.",
        "No se pudo guardar ui_config.toml ({}); los cambios solo valen para esta sesión.",
        "Не удалось сохранить ui_config.toml ({}); изменения только на этот сеанс.",
        "Não foi possível salvar ui_config.toml ({}); as mudanças valem só nesta sessão.",
    ),
    p(
        "{} · Bracket: {}",
        "{} · Medalla: {}",
        "{} · Ранг: {}",
        "{} · Medalha: {}",
    ),
    p(
        "DB cache is already fresh (Meta <24h, Player <1h).",
        "Los datos ya están al día (meta <24 h, jugador <1 h).",
        "Данные уже свежие (мета <24 ч, игрок <1 ч).",
        "Os dados já estão em dia (meta <24 h, jogador <1 h).",
    ),
    p(
        "Synced OpenDota cache.",
        "Datos de OpenDota sincronizados.",
        "Данные OpenDota обновлены.",
        "Dados do OpenDota sincronizados.",
    ),
    p(
        "Synced OpenDota: {}.",
        "OpenDota sincronizado: {}.",
        "OpenDota обновлён: {}.",
        "OpenDota sincronizado: {}.",
    ),
    p(
        "Synced: {} (partial: {}).",
        "Sincronizado: {} (parcial: {}).",
        "Обновлено: {} (частично: {}).",
        "Sincronizado: {} (parcial: {}).",
    ),
    p(
        "Sync cancelled",
        "Sincronización cancelada",
        "Обновление отменено",
        "Sincronização cancelada",
    ),
    p(
        "heroStats (24h TTL)",
        "estadísticas de héroes (24 h)",
        "статистика героев (24 ч)",
        "estatísticas de heróis (24 h)",
    ),
    p(
        "itemConstants (24h TTL)",
        "datos de ítems (24 h)",
        "данные предметов (24 ч)",
        "dados de itens (24 h)",
    ),
    p(
        "itemBuilds (24h TTL)",
        "builds de ítems (24 h)",
        "сборки предметов (24 ч)",
        "builds de itens (24 h)",
    ),
    p(
        "player: Invalid or truncated player comfort JSON payload",
        "jugador: datos de confort no válidos o incompletos",
        "игрок: неверные или неполные данные комфорта",
        "jogador: dados de conforto inválidos ou incompletos",
    ),
    p("player: {}", "jugador: {}", "игрок: {}", "jogador: {}"),
    p("meta: {}", "meta: {}", "мета: {}", "meta: {}"),
    p(
        "player comfort (1h TTL)",
        "confort del jugador (1 h)",
        "комфорт игрока (1 ч)",
        "conforto do jogador (1 h)",
    ),
    p(
        "STRATZ synergy",
        "sinergia de STRATZ",
        "синергия STRATZ",
        "sinergia do STRATZ",
    ),
    // Live capture
    p(
        "IDLE (Waiting for Dota 2 GSI)",
        "EN ESPERA (sin señal GSI de Dota 2)",
        "ОЖИДАНИЕ (нет GSI от Dota 2)",
        "EM ESPERA (sem sinal GSI do Dota 2)",
    ),
    p(
        "LISTENING on {}",
        "ESCUCHANDO en {}",
        "СЛУШАЕТ {}",
        "ESCUTANDO em {}",
    ),
    p(
        "GSI DISABLED ({})",
        "GSI DESACTIVADO ({})",
        "GSI ОТКЛЮЧЁН ({})",
        "GSI DESATIVADO ({})",
    ),
    p(
        "CAP: MANUAL",
        "CAPTURA: MANUAL",
        "ЗАХВАТ: ВРУЧНУЮ",
        "CAPTURA: MANUAL",
    ),
    p("CAP: {}", "CAPTURA: {}", "ЗАХВАТ: {}", "CAPTURA: {}"),
    p(
        "{}: WAIT",
        "{}: EN ESPERA",
        "{}: ОЖИДАНИЕ",
        "{}: AGUARDANDO",
    ),
    p("{}: LIVE", "{}: EN VIVO", "{}: АКТИВЕН", "{}: AO VIVO"),
    p("{}: PAUSED", "{}: EN PAUSA", "{}: ПАУЗА", "{}: PAUSADO"),
    p("{}: ERR", "{}: ERROR", "{}: ОШИБКА", "{}: ERRO"),
    p(
        "Manual pick mode (screen capture inactive).",
        "Elección manual (captura de pantalla inactiva).",
        "Ручной выбор (захват экрана не активен).",
        "Escolha manual (captura de tela inativa).",
    ),
    p(
        "Actively capturing Dota 2 top-bar slots.",
        "Capturando los puestos de la barra superior de Dota 2.",
        "Идёт захват верхней панели Dota 2.",
        "Capturando os slots da barra superior do Dota 2.",
    ),
    p(
        "Capture paused for current game state (lobby/loading/post-game); draft preserved.",
        "Captura en pausa por el estado de la partida (sala, carga o final); el draft se conserva.",
        "Захват на паузе (лобби, загрузка или конец игры); драфт сохранён.",
        "Captura pausada pelo estado da partida (lobby, carregamento ou fim); o draft é mantido.",
    ),
    p(
        "{} (manual pick mode & GSI remain active).",
        "{} (la elección manual y GSI siguen activos).",
        "{} (ручной выбор и GSI работают).",
        "{} (a escolha manual e o GSI continuam ativos).",
    ),
    p(
        "{}; manual pick mode & GSI remain active.",
        "{}; la elección manual y GSI siguen activos.",
        "{}; ручной выбор и GSI работают.",
        "{}; a escolha manual e o GSI continuam ativos.",
    ),
    p(
        "Waiting for visible Dota 2 window",
        "Esperando la ventana de Dota 2",
        "Ожидание окна Dota 2",
        "Aguardando a janela do Dota 2",
    ),
    p(
        "Native Wayland capture is not implemented yet (#13)",
        "La captura nativa en Wayland aún no está disponible (#13)",
        "Захват в Wayland пока не поддерживается (#13)",
        "A captura nativa no Wayland ainda não está disponível (#13)",
    ),
    p(
        "X11 capture unavailable (missing {})",
        "Captura X11 no disponible (falta {})",
        "Захват X11 недоступен (нет {})",
        "Captura X11 indisponível (falta {})",
    ),
    p(
        "Screen capture is unsupported on `{}`",
        "La captura de pantalla no es compatible con `{}`",
        "Захват экрана не поддерживается в `{}`",
        "A captura de tela não é compatível com `{}`",
    ),
    p(
        "Capture backend `{}` is unavailable on `{}`",
        "El método de captura `{}` no está disponible en `{}`",
        "Способ захвата `{}` недоступен в `{}`",
        "O método de captura `{}` não está disponível em `{}`",
    ),
    p(
        "Failed to initialize X11 vision worker",
        "No se pudo iniciar la captura X11",
        "Не удалось запустить захват X11",
        "Não foi possível iniciar a captura X11",
    ),
    p(
        "Failed to initialize Windows Win32 vision worker",
        "No se pudo iniciar la captura de Windows",
        "Не удалось запустить захват Windows",
        "Não foi possível iniciar a captura do Windows",
    ),
    // Shortcut scope
    p(
        "{} (In-App)",
        "{} (en la app)",
        "{} (в приложении)",
        "{} (no app)",
    ),
    p(
        "{} (Global · {})",
        "{} (global · {})",
        "{} (глобально · {})",
        "{} (global · {})",
    ),
    // Composition rules
    p("5 melee", "5 melé", "5 ближних", "5 corpo a corpo"),
    p(
        "4 melee (>= 4 picked)",
        "4 melé (>= 4 elegidos)",
        "4 ближних (>= 4 выбрано)",
        "4 melee (>= 4 escolhidos)",
    ),
    p("5 ranged", "5 a distancia", "5 дальних", "5 à distância"),
    p(
        "No disable (>= 4 picked)",
        "Sin control (>= 4 elegidos)",
        "Нет контроля (>= 4 выбрано)",
        "Sem controle (>= 4 escolhidos)",
    ),
    p(
        "Only 1 disable (5 picked)",
        "Solo 1 control (5 elegidos)",
        "Только 1 контроль (5 выбрано)",
        "Só 1 controle (5 escolhidos)",
    ),
    p(
        "Balanced: 1-3 melee, >= 2 dis, >= 1 init",
        "Equilibrio: 1-3 melé, >= 2 ctrl, >= 1 inic",
        "Баланс: 1-3 ближ., >= 2 контр., >= 1 иниц.",
        "Equilíbrio: 1-3 melee, >= 2 ctrl, >= 1 inic",
    ),
    // Counter traits
    p("Evasion", "Evasión", "Уклонение", "Evasão"),
    p(
        "Heavy Magic / Disable",
        "Mucha magia / control",
        "Магия / контроль",
        "Muita magia / controle",
    ),
    p(
        "High Healing / Regen",
        "Mucha curación / regeneración",
        "Лечение / регенерация",
        "Muita cura / regeneração",
    ),
    p(
        "Ethereal / Ghost Save",
        "Etéreo / salvada Ghost",
        "Эфирность / Ghost",
        "Etéreo / salvamento Ghost",
    ),
    p(
        "Critical Passives",
        "Pasivas críticas",
        "Важные пассивки",
        "Passivas críticas",
    ),
    p(
        "Illusions / Summons",
        "Ilusiones / invocaciones",
        "Иллюзии / призывы",
        "Ilusões / invocações",
    ),
    p(
        "Invisibility",
        "Invisibilidad",
        "Невидимость",
        "Invisibilidade",
    ),
    p(
        "High Physical Burst",
        "Mucho daño físico de golpe",
        "Физический бёрст",
        "Muito dano físico explosivo",
    ),
    // Medals, as Dota 2 names them
    p("Herald", "Heraldo", "Рекрут", "Arauto"),
    p("Guardian", "Guardián", "Страж", "Guardião"),
    p("Crusader", "Cruzado", "Рыцарь", "Cruzado"),
    p("Archon", "Arconte", "Герой", "Arconte"),
    p("Legend", "Leyenda", "Легенда", "Lenda"),
    p("Ancient", "Ancestro", "Властелин", "Ancestral"),
    p("Divine", "Divino", "Божество", "Divino"),
    p("Immortal", "Inmortal", "Титан", "Imortal"),
];

/// Separators of the lists that a synchronisation reports: what it refreshed and what failed.
const LISTS: [&str; 2] = [" + ", "; "];

/// Translates a message produced in English by the session, the adapters or the core. A text that no
/// pattern covers (hero names, operating system errors) comes back unchanged.
pub(in crate::gui) fn localize(lang: UiLanguage, text: &str) -> Cow<'_, str> {
    if lang == UiLanguage::En {
        return Cow::Borrowed(text);
    }
    for message in MESSAGES {
        let Some(values) = captures(message.0[0], text) else {
            continue;
        };
        if values.is_empty() {
            return Cow::Borrowed(message.get(lang));
        }
        let values: Vec<_> = values.iter().map(|value| localize(lang, value)).collect();
        let values: Vec<&dyn std::fmt::Display> = values.iter().map(|v| v as _).collect();
        return Cow::Owned(message.fill(lang, &values));
    }
    for separator in LISTS {
        if text.contains(separator) {
            let parts: Vec<_> = text.split(separator).map(|p| localize(lang, p)).collect();
            return Cow::Owned(parts.join(separator));
        }
    }
    Cow::Borrowed(text)
}

/// Values that turn `template` into `text`, or `None` when it does not match. A value is never empty,
/// so a pattern cannot match its own capture forever.
fn captures<'a>(template: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = template.split("{}");
    let mut rest = text.strip_prefix(parts.next()?)?;
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty().then(Vec::new);
    };
    let mut values = Vec::with_capacity(parts.len());
    for part in middle {
        let (value, after) = rest.split_once(part)?;
        values.push(value);
        rest = after;
    }
    values.push(rest.strip_suffix(last)?);
    values
        .iter()
        .all(|value| !value.is_empty())
        .then_some(values)
}

#[cfg(test)]
pub(in crate::gui) fn messages_in(
    lang: UiLanguage,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    MESSAGES.iter().map(move |m| (m.0[0], m.get(lang)))
}
