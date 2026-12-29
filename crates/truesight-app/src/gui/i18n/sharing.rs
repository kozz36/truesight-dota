//! Texts about sharing test data.

use super::phrases::{Phrase, p};

pub(in crate::gui) const SHARE_TITLE: Phrase = p(
    "Help improve TrueSight?",
    "¿Ayudas a mejorar TrueSight?",
    "Помочь улучшить TrueSight?",
    "Quer ajudar a melhorar o TrueSight?",
);
pub(in crate::gui) const SHARE_INTRO: Phrase = p(
    "While you play, this test version can send the developers the game data that Dota 2 gives to this app. It shows us what can be detected, for example in Midway of Madness.",
    "Mientras juegas, esta versión de prueba puede enviar a los desarrolladores los datos de la partida que Dota 2 da a esta app. Así vemos qué se puede detectar, por ejemplo en Midway of Madness.",
    "Пока вы играете, эта тестовая версия может отправлять разработчикам данные игры, которые Dota 2 передаёт приложению. Так мы увидим, что можно распознать, например в Midway of Madness.",
    "Enquanto você joga, esta versão de teste pode enviar aos desenvolvedores os dados da partida que o Dota 2 fornece a este app. Assim vemos o que dá para detectar, por exemplo no Midway of Madness.",
);
pub(in crate::gui) const SHARE_SENT: Phrase = p(
    "Sent: everything Dota 2 tells this app about the game, such as map, clock, picks, heroes, position, items, skills, gold, statistics and events, with the version of the app and your operating system. If you watch a match, that includes the game data of its players.",
    "Se envía: todo lo que Dota 2 cuenta a esta app sobre la partida, como mapa, reloj, selecciones, héroes, posición, objetos, habilidades, oro, estadísticas y eventos, con la versión de la app y tu sistema operativo. Si ves una partida como espectador, incluye los datos de juego de sus jugadores.",
    "Отправляется: всё, что Dota 2 сообщает приложению об игре: карта, время, выбор героев, герои, позиция, предметы, умения, золото, статистика и события, а также версия приложения и операционная система. Если вы смотрите матч, то и игровые данные его участников.",
    "É enviado: tudo o que o Dota 2 informa a este app sobre a partida, como mapa, relógio, escolhas, heróis, posição, itens, habilidades, ouro, estatísticas e eventos, com a versão do app e seu sistema operacional. Se você assistir a uma partida, isso inclui os dados de jogo dos jogadores.",
);
pub(in crate::gui) const SHARE_NOT_SENT: Phrase = p(
    "Never sent: your Steam ID, names, chat, screenshots or the match number, which becomes a random code.",
    "Nunca se envía: tu Steam ID, nombres, chat, capturas ni el número de partida, que pasa a ser un código al azar.",
    "Никогда не отправляется: ваш Steam ID, имена, чат, снимки экрана и номер матча: он заменяется случайным кодом.",
    "Nunca é enviado: seu Steam ID, nomes, chat, capturas de tela nem o número da partida, que vira um código aleatório.",
);
pub(in crate::gui) const SHARE_KEPT: Phrase = p(
    "It goes to truesight-api.kozz.dev and is deleted after 30 days. You can change this in Options at any time.",
    "Va a truesight-api.kozz.dev y se borra a los 30 días. Puedes cambiarlo en Opciones cuando quieras.",
    "Данные идут на truesight-api.kozz.dev и удаляются через 30 дней. Это можно изменить в настройках в любой момент.",
    "Vai para truesight-api.kozz.dev e é apagado após 30 dias. Você pode mudar isso em Opções quando quiser.",
);
pub(in crate::gui) const SHARE_YES: Phrase = p(
    "Yes, send test data",
    "Sí, enviar datos de prueba",
    "Да, отправлять данные",
    "Sim, enviar dados de teste",
);
pub(in crate::gui) const SHARE_NO: Phrase =
    p("No, thanks", "No, gracias", "Нет, спасибо", "Não, obrigado");
pub(in crate::gui) const SHARE_TOGGLE: Phrase = p(
    "Send test data to the developers",
    "Enviar datos de prueba a los desarrolladores",
    "Отправлять тестовые данные разработчикам",
    "Enviar dados de teste aos desenvolvedores",
);
