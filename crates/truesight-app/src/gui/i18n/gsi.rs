//! Texts about the connection with Dota 2.

use super::phrases::{Phrase, p};

pub(in crate::gui) const GSI_MISSING: Phrase = p(
    "Dota 2 sends no game data, so your hero and items are unknown. Run install-gsi.ps1 (on Linux, copy the GSI file), add -gamestateintegration to the launch options in Steam and restart Dota 2.",
    "Dota 2 no envía datos de la partida, así que no se conocen tu héroe ni tus objetos. Ejecuta install-gsi.ps1 (en Linux, copia el archivo GSI), añade -gamestateintegration a las opciones de lanzamiento en Steam y reinicia Dota 2.",
    "Dota 2 не передаёт данные игры, поэтому ваш герой и предметы неизвестны. Запустите install-gsi.ps1 (в Linux скопируйте файл GSI), добавьте -gamestateintegration в параметры запуска в Steam и перезапустите Dota 2.",
    "O Dota 2 não envia dados da partida, então seu herói e seus itens são desconhecidos. Execute install-gsi.ps1 (no Linux, copie o arquivo GSI), adicione -gamestateintegration às opções de inicialização na Steam e reinicie o Dota 2.",
);
