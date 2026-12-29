//! Texts of the Midway of Madness event view.

use super::phrases::{Phrase, p};

pub(in crate::gui) const MIDWAY_VIEW: Phrase = p(
    "Midway of Madness event view",
    "Vista del evento Midway of Madness",
    "Режим события Midway of Madness",
    "Modo do evento Midway of Madness",
);
pub(in crate::gui) const MIDWAY_VIEW_HOVER: Phrase = p(
    "The overlay shows four-player lineups, items and skills for the event instead of the 5v5 draft. Your team is read from the screen.",
    "El overlay muestra equipos de cuatro, objetos y habilidades del evento en lugar del draft 5v5. Tu equipo se lee de la pantalla.",
    "Оверлей показывает составы из четырёх героев, предметы и умения события вместо драфта 5 на 5. Команда читается с экрана.",
    "O overlay mostra equipes de quatro, itens e habilidades do evento em vez do draft 5v5. Sua equipe é lida da tela.",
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
pub(in crate::gui) const MIDWAY_ITEM_OWNED: Phrase = p(
    "You already have it",
    "Ya lo tienes",
    "Уже есть у вас",
    "Você já tem",
);
pub(in crate::gui) const MIDWAY_ITEM_NEXT: Phrase = p(
    "Next one to get",
    "El siguiente a conseguir",
    "Следующий предмет",
    "O próximo a conseguir",
);
pub(in crate::gui) const MIDWAY_BUY: Phrase = p(
    "NEXT PURCHASE",
    "SIGUIENTE COMPRA",
    "СЛЕДУЮЩАЯ ПОКУПКА",
    "PRÓXIMA COMPRA",
);
pub(in crate::gui) const MIDWAY_BUY_LEFT: Phrase = p(
    "{} gold to go",
    "faltan {} de oro",
    "нужно ещё {} золота",
    "faltam {} de ouro",
);
pub(in crate::gui) const MIDWAY_BUY_READY: Phrase = p(
    "{}: you have the gold",
    "{}: te alcanza el oro",
    "{}: золота хватает",
    "{}: seu ouro é suficiente",
);
pub(in crate::gui) const MIDWAY_BUY_HOVER: Phrase = p(
    "{}: finish what you started, then what most winners with your hero own. It is not the order they bought in, and it uses base prices.",
    "{}: primero lo que ya empezaste, luego lo que más tienen los ganadores con tu héroe. No es el orden en que ellos compraron, y usa precios base.",
    "{}: сначала то, что вы начали, затем то, что чаще всего есть у победителей на вашем герое. Это не порядок их покупок; цены базовые.",
    "{}: primeiro o que você já começou, depois o que os vencedores com seu herói mais têm. Não é a ordem em que eles compraram e usa preços base.",
);
pub(in crate::gui) const MIDWAY_PART_MISSING: Phrase = p(
    "{}: still missing",
    "{}: todavía falta",
    "{}: ещё нет",
    "{}: ainda falta",
);
pub(in crate::gui) const MIDWAY_SKILL_LEVEL: Phrase =
    p("Level {}", "Nivel {}", "Уровень {}", "Nível {}");
pub(in crate::gui) const MIDWAY_SHOP: Phrase =
    p("YOUR SHOP", "TU TIENDA", "ВАШ МАГАЗИН", "SUA LOJA");
pub(in crate::gui) const MIDWAY_SHOP_HOVER: Phrase = p(
    "{}: {}% of the {} sampled winners with your hero had it or built something from it",
    "{}: lo tuvo o lo mejoró el {}% de los {} ganadores de la muestra con tu héroe",
    "{}: был или улучшен у {}% из {} победителей выборки на вашем герое",
    "{}: {}% dos {} vencedores da amostra com seu herói o tiveram ou o melhoraram",
);
pub(in crate::gui) const MIDWAY_SHOP_UNKNOWN: Phrase = p(
    "This icon could not be read",
    "No se pudo leer este icono",
    "Значок не распознан",
    "Não foi possível ler este ícone",
);

// Arranging the sections
pub(in crate::gui) const EDIT_OVERLAY: Phrase = p(
    "Edit the overlay: move or hide sections",
    "Editar el overlay: mover u ocultar secciones",
    "Настроить оверлей: переместить или скрыть разделы",
    "Editar o overlay: mover ou ocultar seções",
);
pub(in crate::gui) const EDIT_DONE: Phrase = p(
    "Finish editing",
    "Terminar de editar",
    "Закончить настройку",
    "Concluir edição",
);
pub(in crate::gui) const EDIT_MOVE_UP: Phrase =
    p("Move up", "Subir", "Переместить выше", "Mover para cima");
pub(in crate::gui) const EDIT_MOVE_DOWN: Phrase =
    p("Move down", "Bajar", "Переместить ниже", "Mover para baixo");
pub(in crate::gui) const EDIT_SHOW: Phrase = p("Show", "Mostrar", "Показать", "Mostrar");
pub(in crate::gui) const EDIT_HIDE: Phrase = p("Hide", "Ocultar", "Скрыть", "Ocultar");
pub(in crate::gui) const SECTION_TEAM: Phrase = p("Team", "Equipo", "Команда", "Equipe");
pub(in crate::gui) const SECTION_NEXT: Phrase = p(
    "Best next hero",
    "Mejor siguiente héroe",
    "Кого взять",
    "Melhor próximo herói",
);
pub(in crate::gui) const SECTION_SHOP: Phrase =
    p("Your shop", "Tu tienda", "Ваш магазин", "Sua loja");
pub(in crate::gui) const SECTION_PURCHASES: Phrase = p(
    "Next purchase",
    "Siguiente compra",
    "Следующая покупка",
    "Próxima compra",
);
pub(in crate::gui) const SECTION_ITEMS: Phrase = p("Items", "Objetos", "Предметы", "Itens");
pub(in crate::gui) const SECTION_SKILLS: Phrase =
    p("Skills", "Habilidades", "Умения", "Habilidades");
