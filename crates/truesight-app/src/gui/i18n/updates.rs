//! Texts about updating the app.

use super::phrases::{Phrase, p};

pub(in crate::gui) const UPDATES: Phrase =
    p("UPDATES", "ACTUALIZACIONES", "ОБНОВЛЕНИЯ", "ATUALIZAÇÕES");
pub(in crate::gui) const UPDATE_OFFICIAL: Phrase =
    p("Official", "Oficial", "Стабильные", "Oficial");
pub(in crate::gui) const UPDATE_OFFICIAL_HOVER: Phrase = p(
    "Finished versions only. If you run a test version, you keep it until a newer official one comes out.",
    "Solo versiones terminadas. Si usas una de prueba, la conservas hasta que salga una oficial más nueva.",
    "Только готовые версии. Если у вас тестовая, она останется, пока не выйдет более новая стабильная.",
    "Só versões finalizadas. Se você usa uma de teste, ela fica até sair uma oficial mais nova.",
);
pub(in crate::gui) const UPDATE_TEST: Phrase =
    p("Test (RC)", "Prueba (RC)", "Тестовые (RC)", "Teste (RC)");
pub(in crate::gui) const UPDATE_TEST_HOVER: Phrase = p(
    "Test versions too: new features earlier, but they can have errors.",
    "También versiones de prueba: novedades antes, pero pueden tener errores.",
    "И тестовые версии: новое появляется раньше, но возможны ошибки.",
    "Também versões de teste: novidades antes, mas podem ter erros.",
);
pub(in crate::gui) const UPDATE_CHECK: Phrase = p(
    "Check for updates",
    "Buscar actualizaciones",
    "Проверить обновления",
    "Buscar atualizações",
);
pub(in crate::gui) const UPDATE_CHECKING: Phrase =
    p("Checking...", "Buscando...", "Проверка...", "Buscando...");
pub(in crate::gui) const UPDATE_NEWEST: Phrase = p(
    "You have the newest version.",
    "Tienes la versión más nueva.",
    "У вас последняя версия.",
    "Você tem a versão mais nova.",
);
pub(in crate::gui) const UPDATE_TO: Phrase = p(
    "Update to {}",
    "Actualizar a {}",
    "Обновить до {}",
    "Atualizar para {}",
);
pub(in crate::gui) const UPDATE_INSTALLING: Phrase = p(
    "Installing {}...",
    "Instalando {}...",
    "Установка {}...",
    "Instalando {}...",
);
pub(in crate::gui) const UPDATE_RESTART: Phrase = p(
    "Restart now",
    "Reiniciar ahora",
    "Перезапустить",
    "Reiniciar agora",
);
pub(in crate::gui) const UPDATE_INSTALLED: Phrase = p(
    "Version {} is installed. Restart the app to use it.",
    "La versión {} está instalada. Reinicia la app para usarla.",
    "Версия {} установлена. Перезапустите приложение.",
    "A versão {} está instalada. Reinicie o app para usá-la.",
);
pub(in crate::gui) const UPDATE_AUTO: Phrase = p(
    "Update automatically",
    "Actualizar automáticamente",
    "Обновлять автоматически",
    "Atualizar automaticamente",
);
pub(in crate::gui) const UPDATE_AUTO_HOVER: Phrase = p(
    "Looks for new versions on GitHub at start and every 6 hours, and installs them while Dota 2 is closed. They are used from the next start on.",
    "Busca versiones nuevas en GitHub al abrir y cada 6 horas, y las instala con Dota 2 cerrado. Se usan desde el siguiente inicio.",
    "Ищет новые версии на GitHub при запуске и каждые 6 часов и ставит их, пока Dota 2 закрыта. Они включаются при следующем запуске.",
    "Busca versões novas no GitHub ao abrir e a cada 6 horas e as instala com o Dota 2 fechado. Elas valem a partir do próximo início.",
);
pub(in crate::gui) const UPDATE_ANNOUNCE: Phrase = p(
    "Tell me about new versions",
    "Avisar de versiones nuevas",
    "Сообщать о новых версиях",
    "Avisar sobre versões novas",
);
pub(in crate::gui) const UPDATE_ANNOUNCE_HOVER: Phrase = p(
    "Asks GitHub at start and every 6 hours whether there is a new version, and shows a notice. Nothing is installed without your click.",
    "Consulta en GitHub al abrir y cada 6 horas si hay una versión nueva, y muestra un aviso. No instala nada sin tu clic.",
    "При запуске и каждые 6 часов спрашивает GitHub о новой версии и показывает сообщение. Без вашего нажатия ничего не ставится.",
    "Consulta o GitHub ao abrir e a cada 6 horas para saber se há versão nova e mostra um aviso. Nada é instalado sem o seu clique.",
);
pub(in crate::gui) const UPDATE_NEW: Phrase = p(
    "There is a new version of the app.",
    "Hay una versión nueva de la app.",
    "Вышла новая версия приложения.",
    "Há uma versão nova do app.",
);
pub(in crate::gui) const UPDATE_LATER: Phrase = p("Later", "Más tarde", "Позже", "Mais tarde");
pub(in crate::gui) const UPDATE_NETWORK: Phrase = p(
    "GitHub could not be reached. Try again later.",
    "No se pudo conectar con GitHub. Prueba más tarde.",
    "Не удалось связаться с GitHub. Попробуйте позже.",
    "Não foi possível acessar o GitHub. Tente mais tarde.",
);
pub(in crate::gui) const UPDATE_CHECKSUM: Phrase = p(
    "The download was damaged and was not installed.",
    "La descarga llegó dañada y no se instaló.",
    "Файл повреждён при загрузке и не установлен.",
    "O download veio corrompido e não foi instalado.",
);
pub(in crate::gui) const UPDATE_FOLDER: Phrase = p(
    "The app cannot write to its folder. Install the new version by hand.",
    "La app no puede escribir en su carpeta. Instala la versión nueva a mano.",
    "Нет доступа к папке приложения. Установите новую версию вручную.",
    "O app não pode gravar em sua pasta. Instale a versão nova manualmente.",
);
pub(in crate::gui) const UPDATE_BROKEN: Phrase = p(
    "The new version does not start on this system. Yours was kept.",
    "La versión nueva no arranca en este sistema. Se conserva la tuya.",
    "Новая версия не запускается в этой системе. Ваша сохранена.",
    "A versão nova não inicia neste sistema. A sua foi mantida.",
);
pub(in crate::gui) const UPDATE_UNSUPPORTED: Phrase = p(
    "There are no downloads for this system.",
    "No hay descargas para este sistema.",
    "Для этой системы нет загрузок.",
    "Não há downloads para este sistema.",
);
