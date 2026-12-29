//! Texts about the connection with Dota 2.

use super::phrases::{Phrase, p};

pub(in crate::gui) const GSI_MISSING: Phrase = p(
    "Dota 2 sends no game data, so your hero and items are unknown. Open Options, CONNECTION WITH DOTA 2, to see which step is missing.",
    "Dota 2 no envía datos de la partida, así que no se conocen tu héroe ni tus objetos. Abre Opciones, CONEXIÓN CON DOTA 2, para ver qué paso falta.",
    "Dota 2 не передаёт данные игры, поэтому ваш герой и предметы неизвестны. Откройте Настройки, СВЯЗЬ С DOTA 2, чтобы увидеть, какого шага не хватает.",
    "O Dota 2 não envia dados da partida, então seu herói e seus itens são desconhecidos. Abra Opções, CONEXÃO COM O DOTA 2, para ver qual passo falta.",
);
pub(in crate::gui) const LINK_SECTION: Phrase = p(
    "CONNECTION WITH DOTA 2",
    "CONEXIÓN CON DOTA 2",
    "СВЯЗЬ С DOTA 2",
    "CONEXÃO COM O DOTA 2",
);
pub(in crate::gui) const LINK_CHECKING: Phrase = p(
    "Checking...",
    "Comprobando...",
    "Проверка...",
    "Verificando...",
);
pub(in crate::gui) const LINK_CHECK: Phrase = p(
    "Check again",
    "Comprobar de nuevo",
    "Проверить снова",
    "Verificar de novo",
);
pub(in crate::gui) const LINK_FILE_OK: Phrase = p(
    "1. Data file installed.",
    "1. Archivo de datos instalado.",
    "1. Файл данных установлен.",
    "1. Arquivo de dados instalado.",
);
pub(in crate::gui) const LINK_FILE_OLD: Phrase = p(
    "1. The data file is from another version. Update it.",
    "1. El archivo de datos es de otra versión. Actualízalo.",
    "1. Файл данных от другой версии. Обновите его.",
    "1. O arquivo de dados é de outra versão. Atualize-o.",
);
pub(in crate::gui) const LINK_FILE_MISSING: Phrase = p(
    "1. The data file is missing in Dota 2.",
    "1. Falta el archivo de datos en Dota 2.",
    "1. В Dota 2 нет файла данных.",
    "1. Falta o arquivo de dados no Dota 2.",
);
pub(in crate::gui) const LINK_NO_DOTA: Phrase = p(
    "1. Dota 2 was not found. In Steam, right-click Dota 2 > Manage > Browse local files, and paste the path of that folder here.",
    "1. No se encontró Dota 2. En Steam, clic derecho en Dota 2 > Administrar > Ver archivos locales, y pega aquí la ruta de esa carpeta.",
    "1. Dota 2 не найдена. В Steam нажмите правой кнопкой на Dota 2 > Управление > Просмотреть локальные файлы и вставьте сюда путь к этой папке.",
    "1. O Dota 2 não foi encontrado. Na Steam, clique com o botão direito em Dota 2 > Gerenciar > Explorar arquivos locais e cole aqui o caminho dessa pasta.",
);
pub(in crate::gui) const LINK_INSTALL: Phrase = p(
    "Install file",
    "Instalar archivo",
    "Установить файл",
    "Instalar arquivo",
);
pub(in crate::gui) const LINK_UPDATE: Phrase = p(
    "Update file",
    "Actualizar archivo",
    "Обновить файл",
    "Atualizar arquivo",
);
pub(in crate::gui) const LINK_INSTALLED: Phrase = p(
    "File installed. If Dota 2 is open, restart it.",
    "Archivo instalado. Si Dota 2 está abierto, reinícialo.",
    "Файл установлен. Если Dota 2 открыта, перезапустите её.",
    "Arquivo instalado. Se o Dota 2 estiver aberto, reinicie-o.",
);
pub(in crate::gui) const LINK_FAILED: Phrase = p(
    "The file could not be written. Check that you can write in the Dota 2 folder.",
    "No se pudo escribir el archivo. Comprueba que puedes escribir en la carpeta de Dota 2.",
    "Не удалось записать файл. Проверьте, есть ли у вас доступ на запись в папку Dota 2.",
    "Não foi possível gravar o arquivo. Verifique se você pode gravar na pasta do Dota 2.",
);
pub(in crate::gui) const LINK_LAUNCH_OK: Phrase = p(
    "2. Launch option added in Steam.",
    "2. Opción de lanzamiento añadida en Steam.",
    "2. Параметр запуска добавлен в Steam.",
    "2. Opção de inicialização adicionada na Steam.",
);
pub(in crate::gui) const LINK_LAUNCH_ABSENT: Phrase = p(
    "2. Add -gamestateintegration in Steam. If you just did, Steam saves it when it closes.",
    "2. Añade -gamestateintegration en Steam. Si acabas de hacerlo, Steam lo guarda al cerrarse.",
    "2. Добавьте -gamestateintegration в Steam. Если вы только что это сделали, Steam сохранит его при закрытии.",
    "2. Adicione -gamestateintegration na Steam. Se você acabou de fazer isso, a Steam salva ao fechar.",
);
pub(in crate::gui) const LINK_LAUNCH_UNKNOWN: Phrase = p(
    "2. Steam's settings were not found. Check that -gamestateintegration is in the launch options.",
    "2. No se encontró la configuración de Steam. Comprueba que -gamestateintegration esté en los parámetros de inicio.",
    "2. Настройки Steam не найдены. Проверьте, что -gamestateintegration есть в параметрах запуска.",
    "2. A configuração da Steam não foi encontrada. Verifique se -gamestateintegration está nas opções de inicialização.",
);
pub(in crate::gui) const LINK_COPY: Phrase = p(
    "Copy text",
    "Copiar texto",
    "Копировать текст",
    "Copiar texto",
);
pub(in crate::gui) const LINK_COPIED: Phrase = p("Copied", "Copiado", "Скопировано", "Copiado");
pub(in crate::gui) const LINK_DATA_OK: Phrase = p(
    "3. Receiving data from Dota 2.",
    "3. Se reciben datos de Dota 2.",
    "3. Данные от Dota 2 поступают.",
    "3. Recebendo dados do Dota 2.",
);
pub(in crate::gui) const LINK_DATA_WAITING: Phrase = p(
    "3. No data yet. It arrives when you enter a match.",
    "3. Aún no hay datos. Llegan al entrar en una partida.",
    "3. Данных пока нет. Они появятся, когда вы войдёте в матч.",
    "3. Ainda não há dados. Eles chegam ao entrar em uma partida.",
);
pub(in crate::gui) const LINK_DATA_NONE: Phrase = p(
    "3. A match is on screen but Dota 2 sends no data. Finish steps 1 and 2 and restart Dota 2.",
    "3. Hay una partida en pantalla, pero Dota 2 no envía datos. Completa los pasos 1 y 2 y reinicia Dota 2.",
    "3. На экране матч, но Dota 2 не передаёт данные. Выполните шаги 1 и 2 и перезапустите Dota 2.",
    "3. Há uma partida na tela, mas o Dota 2 não envia dados. Conclua os passos 1 e 2 e reinicie o Dota 2.",
);
pub(in crate::gui) const LINK_PORT_TAKEN: Phrase = p(
    "3. The app cannot listen for data: another program, or another copy of this app, uses port 4001. Close it and restart the app.",
    "3. La app no puede escuchar los datos: otro programa, u otra copia de esta app, usa el puerto 4001. Ciérralo y reinicia la app.",
    "3. Приложение не может принимать данные: порт 4001 занят другой программой или другой копией приложения. Закройте её и перезапустите приложение.",
    "3. O app não consegue receber os dados: outro programa, ou outra cópia deste app, usa a porta 4001. Feche-o e reinicie o app.",
);
/// Shown at the start, when the installed file is not the one of this version.
pub(in crate::gui) const LINK_NOTICE_OLD: Phrase = p(
    "This version needs a newer Dota 2 data file. Update it in Options, CONNECTION WITH DOTA 2.",
    "Esta versión necesita un archivo de datos de Dota 2 más nuevo. Actualízalo en Opciones, CONEXIÓN CON DOTA 2.",
    "Этой версии нужен более новый файл данных Dota 2. Обновите его в Настройках, СВЯЗЬ С DOTA 2.",
    "Esta versão precisa de um arquivo de dados do Dota 2 mais novo. Atualize-o em Opções, CONEXÃO COM O DOTA 2.",
);
pub(in crate::gui) const LINK_NOTICE_MISSING: Phrase = p(
    "The Dota 2 data file is not installed. Install it in Options, CONNECTION WITH DOTA 2.",
    "El archivo de datos de Dota 2 no está instalado. Instálalo en Opciones, CONEXIÓN CON DOTA 2.",
    "Файл данных Dota 2 не установлен. Установите его в Настройках, СВЯЗЬ С DOTA 2.",
    "O arquivo de dados do Dota 2 não está instalado. Instale-o em Opções, CONEXÃO COM O DOTA 2.",
);

// Labels of the drawing, as Steam writes them. Spanish differs between Spain and Latin America.
pub(in crate::gui) const STEAM_LIBRARY: Phrase =
    p("LIBRARY", "BIBLIOTECA", "БИБЛИОТЕКА", "BIBLIOTECA");
pub(in crate::gui) const STEAM_PROPERTIES: Phrase = p(
    "Properties...",
    "Propiedades...",
    "Свойства...",
    "Propriedades...",
);
pub(in crate::gui) const STEAM_GENERAL: Phrase = p("General", "General", "Общие", "Geral");
pub(in crate::gui) const STEAM_LAUNCH: Phrase = p(
    "Launch Options",
    "Parámetros de inicio / Configuraciones de lanzamiento",
    "Параметры запуска",
    "Opções de inicialização",
);
pub(in crate::gui) const STEAM_RIGHT_CLICK: Phrase = p(
    "Right-click Dota 2",
    "Clic derecho en Dota 2",
    "Правый клик по Dota 2",
    "Clique direito em Dota 2",
);
pub(in crate::gui) const STEAM_PASTE: Phrase = p(
    "Paste the text here",
    "Pega aquí el texto",
    "Вставьте текст сюда",
    "Cole o texto aqui",
);
