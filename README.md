# Glasem Desktop

**Windows x64 · 0.3.0**

[Скачать ZIP для Windows](https://github.com/RichRussianKids/Glasem/releases/download/v0.3.0/Glasem-0.3.0-win64.zip) · [Релизы](https://github.com/RichRussianKids/Glasem/releases)

Распакуйте архив целиком в новую папку. Выберите один из двух режимов.

### Glasem.exe — новый интерфейс

Папки, список чатов и переписка расположены на трёх отдельных панелях. Glasem читает текущие обои Windows, размывает их на компьютере и рисует под содержимым окна. Через промежутки видны рабочий стол или другие окна. У текста, фотографий и элементов управления сохраняется полная яркость. Если обои прочитать не удалось, используется сине-серый градиент. На нескольких мониторах или при нестандартном режиме масштабирования совпадение с обоями может быть неточным.

1. Запустите **Glasem.exe**. Для этого режима требуется [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
2. В Telegram на телефоне откройте «Настройки → Устройства → Подключить устройство» и отсканируйте QR-код. Для этого режима нужен отдельный вход. Доступен и вход по номеру телефона.
3. Откройте переписку. Стекло включено сразу. Папки соответствуют вашему аккаунту. В узком окне используется адаптивная раскладка Telegram.
4. Наведите курсор на правый верхний край, чтобы увидеть кнопки окна. Кнопка **◫** переключает оформление Glasem и стандартное оформление Telegram Web до перезапуска. Для перемещения тяните за верхний край над перепиской, для изменения размера — за нижний правый угол.

Приложение на Rust загружает [Telegram Web K](https://web.telegram.org/k/) через WebView2 и применяет локальное оформление. При обновлении [Web K](https://github.com/morethanwords/tweb) часть стилей может потребовать адаптации. Оформление переключается на время работы приложения, а вход сохраняется в `%LOCALAPPDATA%\Glasem\Web`. Не передавайте данные профиля другим людям.

### Glasem-Ayu.exe — режим AyuGram

Открывает оригинальный [AyuGram Desktop 7.2.9](https://github.com/AyuGram/AyuGramDesktop/releases/tag/v7.2.9) с профилем версий 0.2.x в `%LOCALAPPDATA%\Glasem\Desktop`. Для этого режима оставьте рядом папку **core**. Если предыдущая версия уже работает, сначала завершите её через трей.

Режим призрака, история изменений и другие дополнения AyuGram доступны здесь. У этого режима свой интерфейс и прежняя настройка прозрачности всего окна через значок **G** в трее. Тема **Glasem.tdesktop-theme** предназначена для ручного импорта в AyuGram. Оболочка проверяет SHA-256 ядра при запуске. Обновляйте пакет целиком.

Glasem — независимый проект. Приложение не подписано. В новой версии проверены окно с тестовой перепиской и экран входа Telegram Web. Работа с реальным аккаунтом после входа не проверялась.


## Исходный код и сборка

В каталоге **desktop** находится полное дерево [AyuGram Desktop v7.2.9](https://github.com/AyuGram/AyuGramDesktop/tree/d4b7546e77f93ac4c9bb53a3fcf7e9ffbbecf1b5) с изменениями для отдельной сборки **GlasemCore.exe**. У неё свои идентификаторы приложения, значок, оформление QR, заголовки и встроенная тёмная тема. Эта сборка C++/Qt пока не проверена и не включена в готовый архив. Для неизменённых исходников бинарного ядра выпуска см. [полный исходный архив AyuGram](https://github.com/AyuGram/AyuGramDesktop/releases/download/v7.2.9/AyuGramDesktop-7.2.9-full.tar.gz).

Для сборки и проверок нужны Node.js, Windows x64, PowerShell 7, Rust stable MSVC, C++ Build Tools и Windows SDK. В корне репозитория выполните

```powershell
node --check src/layout.js
cargo fmt --check
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
./tools/package.ps1
```

Скрипт загружает официальный архив 7.2.9, сверяет контрольную сумму и создаёт ZIP в `target/dist`. Для сборки без скачивания укажите `-Archive C:\path\AyuGram.zip`. Пересобрать тему можно командой `./tools/theme.ps1`.

Для проверки расположения элементов на локальных тестовых данных без входа выполните `cargo run --release --locked --features layout-test`. Эту возможность включает только отдельная тестовая сборка.

### Сборка с собственным ядром

Получите зависимости через `git submodule update --init --recursive` из корня Glasem. Используйте [инструкции для Windows](desktop/docs/building-win.md) в каталоге desktop, учитывая имя каталога. Нужны MSVC 14.44, ATL, MFC, SDK 10.0.26100 и собственные [параметры Telegram API](https://core.telegram.org/api/obtaining_api_id). При конфигурации передайте `-D DESKTOP_APP_DISABLE_AUTOUPDATE=ON`. Соберите цель Telegram в Debug. Затем укажите путь к своему ядру

```powershell
./tools/package.ps1 -NativeCore .\desktop\out\Debug\GlasemCore.exe
```

Скрипт закрепит SHA-256 собранного ядра в Rust-модуле и создаст отдельный архив для тестирования.

## Авторство

Основано на [AyuGram Desktop](https://github.com/AyuGram/AyuGramDesktop) от Radolyn и участников проекта и [Telegram Desktop](https://github.com/telegramdesktop/tdesktop). Сохраняются [GPLv3](LICENSE), [уведомления об авторских правах](desktop/LEGAL) и лицензии зависимостей.
