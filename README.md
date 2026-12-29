# Glasem Rust · 0.6.0-beta.7

Экспериментальный клиент Telegram для Windows x64 на Rust. Интерфейс и переписка работают в одном окне. WebView, Qt и отдельный AyuGram для запуска не нужны. Это независимый проект, часть функций AyuGram ещё предстоит перенести.

[Установщик и портативная версия для Windows x64](https://github.com/RichRussianKids/Glasem/releases/tag/v0.6.0-beta.7)

## Запуск

Установщик создаёт ярлык **Glasem Rust** в меню «Пуск». Он устанавливает клиент в отдельную папку и сохраняет старую версию Glasem 0.5.1. Установщик и программа без цифровой подписи. Для просмотра интерфейса без аккаунта запустите Glasem.exe --demo.

Если вы входили через Rust-альфу, клиент попробует открыть её сеанс. Для перехода с Web или Qt потребуется отдельный вход. Если сохранённого сеанса нет, Glasem сам запрашивает QR-код. Пользователю не нужно регистрировать приложение.

На телефоне откройте **Telegram → Настройки → Устройства → Подключить устройство** и отсканируйте код. Если включена двухэтапная проверка, введите облачный пароль. Также доступен вход по номеру телефона. [Описание QR-входа в Telegram](https://core.telegram.org/api/qr-login).

## Новое в beta.7

- Откройте меню ☰ или настройки сочетанием **Ctrl + запятая**. В разделе «Оформление» можно менять цвет, прозрачность и радиус размытия меню.
- Нажмите имя чата и выберите вкладку, чтобы развернуть список файлов, ссылок или музыки. Звуковые файлы до 32 МБ можно слушать внутри клиента.
- В меню сообщения доступны перевод через Telegram, пересылка с подтверждением получателя и копирование имени файла.
- В профиле группы доступны участники активного разговора, планирование при наличии прав и напоминания. Для входа в голосовой чат нажмите «Присоединиться к разговору» и подтвердите вход. Используются аудиоустройства Windows с выключенной передачей микрофона. Групповой звук экспериментальный, обработка до 64 участников. Вход в живую группу не проверен.

## Личные звонки · экспериментальная функция

Нажмите трубку в личной переписке или **Звонок** в профиле. Проверьте собеседника и подтвердите вызов. Для входящих откройте **Ctrl+, → AyuGram → Принимать личные звонки в Glasem**. По умолчанию входящие выключены. Glasem должен оставаться запущенным. Во время разговора можно отключить микрофон, сверить четыре эмодзи с собеседником и завершить вызов.

Голос передаётся через устройства Windows по умолчанию. При прямом соединении участники могут узнать IP-адреса друг друга. Если Telegram запрещает прямое соединение, Glasem прерывает установку связи. Поддерживаются личные звонки с IPv4, UDP и совместимым WebRTC 8/9. Режим только через ретранслятор пока недоступен. При подтверждении звонка можно выбрать видео. Для передачи изображения после соединения включите камеру вручную. Локальный тест передаёт синтетический звук и видео H.264 между двумя экземплярами движка. Звонок с официальным клиентом и физическими устройствами ещё не проверен.

## Действия в переписке

Щёлкните сообщение правой кнопкой мыши, чтобы поставить или убрать реакцию, отправить сообщение в «Избранное» или изменить закрепление. Доступность зависит от прав в чате. Новая реакция заменяет ваш набор реакций. «Скрыть до перезапуска» действует локально в открытой переписке. Над лентой появится кнопка возврата. В настройках AyuGram можно изменить метку отредактированного сообщения или оставить поле пустым.

## Оформление

С beta.5 клиент передаёт Windows прозрачность каждого пикселя интерфейса через UpdateLayeredWindow. Это устраняет зависимость от сохранения альфа-канала при выводе окна OpenGL. Буфер содержит только рисунок самого клиента и хранится в памяти. Обработка каждого кадра требует дополнительного копирования, особенно на больших мониторах.

Откройте настройки кнопкой в заголовке или клавишами **Ctrl+,**. Чтобы переместить окно, удерживайте Alt и перетаскивайте мышью. При малой ширине список чатов сворачивается до аватаров.

| Раскладка | Расположение папок |
| --- | --- |
| Glasem | Слева от списка чатов |
| Telegram | Внутри списка чатов |
| Зеркало | Список и папки справа |
| Центр | Между списком и перепиской |
| Студия | Горизонтально вверху |
| Компакт | Снизу, слева только аватары |

По умолчанию выбран **Живой фон**. В режиме Air на Windows 11 фон размывается под панелями, а между ними остаются прозрачные зазоры. В разделе **Оформление** включите **Размытие** и настройте ползунок **Сила размытия** от 1 до 48 px. Windows добавляет базовое размытие. Если Air недоступен, вместо него используется общий Acrylic с системным радиусом.

В режиме **Статичные обои** можно выбрать радиус от 1 до 48 px. Для обоих режимов доступны масштаб, размер текста, скругление панелей, сообщений и аватаров, оттенок и затемнение.

## Профили

В карточке есть телефон, адрес, QR-код публичной ссылки, управление уведомлениями и редактирование контакта. Отображаются только доступные данные Telegram. Для личного аудиозвонка откройте профиль и нажмите **Звонок**. Номер телефона собеседника не нужен.

Вкладки профиля показывают общие медиа, сохранённые сообщения из чата, документы и ссылки. Вложения можно сохранить под новым именем до 256 МБ. Для защищённых и временных сообщений скачивание отключено.

Нажмите имя или аватар собеседника в шапке. В списке диалогов доступно меню по правой кнопке мыши → **Профиль**. Карточка показывает доступные фото, описание, имя пользователя и ID. Нажмите имя пользователя или ID для копирования. Время последнего посещения отображается в местном часовом поясе. Если Telegram передал только приблизительный интервал, он отображается без точной даты.

## Настройки AyuGram

- Реакции и их количество можно показывать отдельно в личных чатах, группах и каналах. Для пользовательских эмодзи используется значок ✦. Фильтр Zalgo скрывает серии из четырёх и более наложенных знаков в тексте и превью. При копировании сохраняется исходный текст.

- Режим призрака блокирует автоматические отметки прочтения. Отдельно можно запросить статус «не в сети» при включении и разрешить отправку отметки после собственного сообщения. Постоянная невидимость не гарантируется. Через меню переписки можно вручную отметить чат прочитанным или непрочитанным.
- Сохранение удалённого текста и история правок по умолчанию выключены. Они учитывают полученный обычный текст при запущенном приложении. Нужны исходный текст и событие удаления. Вложения, временные и защищённые сообщения пропускаются. Для ботов есть отдельный переключатель. История правок открывается правой кнопкой мыши на сообщении.
- Есть тихая отправка, скрытие превью и счётчиков, фильтр текста по регулярному выражению, отображение ID и секунд, отключение предпросмотра ссылок и скрытие кнопки вложений. Правая кнопка мыши на кнопке отправки позволяет выбрать отправку без звука или через 1, 15 либо 60 минут.
- Поиск, фильтрация папок и закреплённые сообщения ограничены загруженной историей и диалогами. Для просмотра старых сообщений нажмите «Ранее». Список чатов загружается автоматически страницами по 100 диалогов.

## Данные и обновления

Сеанс хранится в %LOCALAPPDATA%\Glasem\session.bin. Локальная история изменений и удалений хранится в history-<ID>.bin. Оба файла защищены через Windows DPAPI для текущего пользователя. Не передавайте эти файлы другим людям. Лимит общего кеша составляет 1000 сообщений, для каждого сохраняется до 10 предыдущих версий. Чтобы очистить архив, отключите обе опции до выхода из аккаунта. Удаление приложения сохраняет профиль. Настройки и выражение фильтра записываются в preferences.json. API Hash, код и пароль в настройки не записываются.

Автообновление на вкладке «Аккаунт» по умолчанию выключено. При включении проверяется стабильный релиз на GitHub. Для обновления используется архив с именем Glasem-Rust-<версия>-win64.zip. Клиент сверяет размер и SHA-256 по данным GitHub и заменяет исполняемый файл при выходе. Предыдущая версия остаётся в Glasem.exe.previous.

## Ограничения беты

Вход, доставка сообщений и синхронизация с реальным аккаунтом ещё не проверены. Отсутствуют групповые видеозвонки, истории Telegram, несколько аккаунтов, полный набор действий с мультимедиа, плагины и часть расширенных настроек AyuGram. Для эмодзи вне комплекта используются системные шрифты.

## Сборка

Владелец проекта один раз [регистрирует приложение в Telegram](https://my.telegram.org/apps). Укажите TELEGRAM_API_ID и TELEGRAM_API_HASH в GitHub Actions Secrets или в переменных окружения при локальной сборке. Значения попадают в исполняемый файл и могут быть извлечены. Не добавляйте их в исходники. Без регистрации доступны тесты и демо. Упаковка проверяет выдачу QR через Telegram без входа в аккаунт. Ветка rust/unified собирает артефакты при наличии ключей, тег вида v0.6.0-beta.2 публикует предварительный релиз после проверки.

Нужны Rust 1.100 или новее с целью Windows MSVC и Windows SDK. Для MSI нужны WiX 5 и WixToolset.UI.wixext. Из корня репозитория в PowerShell 7 выполните

```powershell
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
cargo build --locked --release
./tools/package.ps1
```

Команда cargo run --release --features preview предназначена для локальной проверки раскладок на вымышленных данных и сохраняет PNG в рабочий каталог. Не используйте эту сборку для распространения.

## Происхождение и лицензия

Glasem распространяется под [GNU GPL v3](LICENSE). Правило тихой отправки и логика фильтрации адаптированы из AyuGram Desktop, © Radolyn, 2026, ревизия `b4ae06c`. См. [ayu_settings.cpp](https://github.com/AyuGram/AyuGramDesktop/blob/b4ae06c3e4b9831027c863e5dbb0a70fe8b66404/Telegram/SourceFiles/ayu/ayu_settings.cpp) и [filters_controller.cpp](https://github.com/AyuGram/AyuGramDesktop/blob/b4ae06c3e4b9831027c863e5dbb0a70fe8b66404/Telegram/SourceFiles/ayu/features/filters/filters_controller.cpp).

Интерфейс использует [egui](https://github.com/emilk/egui) и [window-vibrancy](https://github.com/tauri-apps/window-vibrancy). Для подключения к Telegram используется [grammers](https://codeberg.org/Lonami/grammers).

Голосовой модуль использует [Crangram](https://github.com/samoylenkodmitry/crangram/tree/9894c4c7ba3fa0e3d61cc094f4cabb43b5b3cc10), opus-pure и CPAL. Лицензия Crangram приведена ниже.

MIT License

Copyright (c) 2026 Dmitry Samoylenko and Cranpose contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Групповой звук использует [tgcalls-rs](https://github.com/omauser119/tgcalls-rs) с WebRTC на Rust.

## Emoji artwork

[Fluent Emoji 3D](https://github.com/lobehub/fluent-emoji) · Copyright © 2023 LobeHub. Based on [Microsoft Fluent Emoji](https://github.com/microsoft/fluentui-emoji). Packaged as WebP.

    MIT License

    Copyright (c) Microsoft Corporation.

    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:

    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE
