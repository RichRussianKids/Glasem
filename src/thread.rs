use super::*;
impl Glasem {
    pub fn thread(&mut self, ctx: &Context) {
        let Some(chat) = self
            .account
            .chats
            .iter()
            .find(|c| Some(c.id) == self.account.selected)
            .cloned()
        else {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                let c = ui.max_rect().center();
                gem(ui.painter(), c - vec2(0., 48.), 38.);
                label(
                    ui.painter(),
                    c + vec2(0., 24.),
                    Align2::CENTER_CENTER,
                    crate::lang::t("Select a chat", "Выберите чат"),
                    23.,
                    true,
                    INK,
                );
            });
            return;
        };
        let id = chat.id;
        let demo = self.account.stage == Stage::Demo;
        let mut jump = None;
        let mut audio_request = None;
        let mut copy_photo = None;
        let mut later = None;
        let room = ctx.available_rect().width();
        let (inset, extra) = margins(room, self.prefs.column_width);
        let classic = self.prefs.layout == LayoutMode::Telegram;
        TopBottomPanel::top("contact")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin {
                left: inset,
                right: inset,
                top: if room > 500. { 50 } else { 26 },
                bottom: 15,
            }))
            .show(ctx, |ui| column(ui,extra,|ui|{
                ui.horizontal(|ui| {
                    let span = ui.available_width();
                    let phone = self.callable(&chat) && span >= 321.;
                    let tools = if phone { 147. } else { 103. };
                    let width =
                        (span - tools).clamp(90., if classic { span.max(90.) } else { 302. });
                    ui.spacing_mut().item_spacing.x = 0.;
                    let empty = (span - width - tools).max(0.);
                    if empty > 0. {
                        let (_, d) = ui.allocate_exact_size(vec2(empty, 50.), Sense::drag());
                        if d.drag_started() {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                    }
                    let (r, header) = ui.allocate_exact_size(vec2(width, 54.), Sense::click());
                    let bg = tint(6, 12, 22, if classic { 217 } else { 168 });
                    let radius = self.prefs.curve.min(11);
                    ui.painter().rect_filled(
                        r.expand(6.),
                        radius,
                        if header.hovered() {
                            tint(9, 20, 34, 205)
                        } else {
                            bg
                        },
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(r.right_top() + vec2(16., -6.), vec2(tools - 10., 66.)),
                        radius,
                        bg,
                    );
                    let p = ui.painter_at(r.with_max_x(r.right() - 59.));
                    let center = r.right_center() - vec2(27., 0.);
                    self.portrait(ui, center, 22., &chat);
                    label(
                        &p,
                        r.min + vec2(10., 15.),
                        Align2::LEFT_CENTER,
                        &chat.name,
                        16.,
                        true,
                        INK,
                    );
                    let activity=self.account.activity.label(&chat,&self.account.chats,self.prefs.streamer);let composing=activity.is_some();let subtitle=activity.unwrap_or_else(||chat.subtitle());
                    label(
                        &p,
                        r.min + vec2(10., 37.),
                        Align2::LEFT_CENTER,
                        if self.prefs.show_id {
                            format!("{subtitle} · {id}")
                        } else {
                            subtitle
                        },
                        13.,
                        false,
                        if composing || chat.online() {
                            self.prefs.accent()
                        } else {
                            DIM
                        },
                    );
                    if header.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.open_profile(&chat);
                    }
                    ui.add_space(24.);
                    ui.spacing_mut().item_spacing.x = 10.;
                    if phone
                        && icon(
                            ui,
                            "phone",
                            crate::lang::t("Call on Telegram", "Позвонить в Telegram"),
                            false,
                        )
                    {
                        self.account.dial = Some(chat.clone());
                    }
                    if icon(
                        ui,
                        "search",
                        crate::lang::t("Search chat", "Поиск в чате"),
                        self.account.find.is_some(),
                    ) {
                        self.account.browser = Default::default();
                        self.account.find = if self.account.find.is_some() {
                            None
                        } else {
                            Some(String::new())
                        };
                    }
                    ui.visuals_mut().button_frame = false;
                    dots(
                        ui,
                        (
                            self.prefs.menu_color,
                            self.prefs.menu_alpha,
                            self.prefs.menu_blur,
                        ),
                        |ui| {
                            if !demo && chat.writable() {
                                if message_menu::row(
                                    ui,
                                    "clock",
                                    lang::t("Scheduled messages", "Отложенные сообщения"),
                                )
                                .clicked()
                                {
                                    self.request(Request::Tools(id, suite::Job::List));
                                    ui.close();
                                }
                                if (chat.channel || chat.group)
                                    && message_menu::row(
                                        ui,
                                        "edit",
                                        lang::t("Create poll", "Создать опрос"),
                                    )
                                    .clicked()
                                {
                                    self.account.tools.poll();
                                    ui.close();
                                }
                            }
                            if message_menu::row(
                                ui,
                                "ghost",
                                if self.prefs.ghost_chats.contains(&id) {
                                    lang::t("Remove chat ghost rule", "Снять правило призрака")
                                } else {
                                    lang::t("Always hide reads here", "Скрывать прочтение здесь")
                                },
                            )
                            .clicked()
                            {
                                if !self.prefs.ghost_chats.remove(&id) {
                                    self.prefs.ghost_chats.insert(id);
                                }
                                self.save_prefs();
                                ui.close();
                            }
                            if !demo&&(self.prefs.keep_deleted||self.prefs.keep_edits){
if self.prefs.archive_excluded.contains(&id){
if message_menu::row(ui,"archive",lang::t("Resume local history","Возобновить историю")).clicked(){self.prefs.archive_excluded.remove(&id);self.save_prefs();ui.close();}
}else{
message_menu::sub(ui,"hide",lang::t("Exclude from history","Исключить из истории"),|ui|{
ui.set_max_width(235.);
ui.label(lang::t("This clears locally saved edits and deleted text for this chat only. Telegram is unaffected.","Локальные правки и удалённые тексты этого чата будут очищены. Переписка в Telegram сохранится."));
if ui.button(lang::t("Clear and exclude","Очистить и исключить")).clicked(){
self.prefs.archive_excluded.insert(id);self.account.archive.apply(&self.prefs);
if let Some(rows)=self.account.messages.get_mut(&id){rows.retain(|m|!m.deleted);}
if let Err(err)=self.account.archive.flush(){self.error=err.to_string();}
self.save_prefs();ui.close();
}
});}}
if message_menu::row(
                                ui,
                                "archive",
                                lang::t("Local history", "Локальная история"),
                            )
                            .clicked()
                            {
                                self.open_settings(11);
                                self.account.journal = archive::Journal::for_chat(Some(id));
                                ui.close();
                            }
                            if message_menu::row(ui, "user", crate::lang::t("Profile", "Профиль"))
                                .clicked()
                            {
                                self.open_profile(&chat);
                                ui.close();
                            }
                            if message_menu::row(
                                ui,
                                "copy",
                                crate::lang::t("Copy ID", "Копировать ID"),
                            )
                            .clicked()
                            {
                                ctx.copy_text(id.to_string());
                                ui.close();
                            }
                            if self.account.stage == Stage::Chats {
                                ui.separator();
                                if !chat.own_dialog
                                    && message_menu::row(
                                        ui,
                                        if chat.muted() { "bell" } else { "muted" },
                                        if chat.muted() {
                                            lang::t("Unmute", "Включить звук")
                                        } else {
                                            lang::t("Mute", "Выключить звук")
                                        },
                                    )
                                    .clicked()
                                {
                                    self.account.dialog.choice =
                                        Some((chat.clone(), dialog::Action::Mute(chat.toggle_mute())));
                                    ui.close();
                                }
                                for (read, name) in [
                                    (true, crate::lang::t("Mark as read", "Отметить прочитанным")),
                                    (
                                        false,
                                        crate::lang::t("Mark as unread", "Отметить непрочитанным"),
                                    ),
                                ] {
                                    if read == (chat.unread > 0)
                                        && message_menu::row(ui, "read", name).clicked()
                                    {
                                        self.account.dialog.choice =
                                            Some((chat.clone(), dialog::Action::Read(read)));
                                        ui.close();
                                    }
                                }
                            }
                            if message_menu::row(
                                ui,
                                "ghost",
                                crate::lang::t("AyuGram settings", "Настройки AyuGram"),
                            )
                            .clicked()
                            {
                                self.tab = 1;
                                self.settings = true;
                                ui.close();
                            }
                        },
                    );
                });
                if let Some(pin) = self.account.messages.get(&id).and_then(|v| {
                    v.iter().rev().find(|m| {
                        m.pinned
                            && !m.deleted
                            && !self.account.hidden.contains(&(id, m.id))
                            && !self.account.dismissed.contains(&(id, m.id))
                    })
                }) {
                    ui.add_space(10.);
                    let mid = pin.id;
                    let text = snippet(
                        &self
                            .prefs
                            .display(&links::preview(&pin.text, &pin.entities)),
                        75,
                    );
                    Frame::NONE
                        .fill(tint(12, 21, 35, 135))
                        .corner_radius(14)
                        .inner_margin(Margin::symmetric(12, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width((ui.available_width() - 50.).max(50.));
                                    ui.colored_label(
                                        self.prefs.accent(),
                                        crate::lang::t("Pinned message", "Закреплённое сообщение"),
                                    );
                                    if ui
                                        .add(Label::new(text).truncate().sense(Sense::click()))
                                        .clicked()
                                    {
                                        jump = Some(mid);
                                    }
                                });
                                if icon(
                                    ui,
                                    "close",
                                    crate::lang::t("Hide pinned message", "Скрыть закрепление"),
                                    false,
                                ) {
                                    self.account.dismissed.insert((id, mid));
                                }
                            });
                        });
                }
                if self.account.hidden.iter().any(|(chat, _)| *chat == id)
                    && ui
                        .small_button(crate::lang::t(
                            "Show hidden messages",
                            "Вернуть скрытые сообщения",
                        ))
                        .clicked()
                {
                    self.account.hidden.retain(|(chat, _)| *chat != id);
                }
                if self.pattern.is_some() {
                    let shown = self.account.revealed.contains(&id);
                    if ui
                        .small_button(if shown {
                            crate::lang::t("Apply filter", "Применить фильтр")
                        } else {
                            crate::lang::t(
                                "Show hidden messages here",
                                "Показать скрытые в этом чате",
                            )
                        })
                        .clicked()
                    {
                        if shown {
                            self.account.revealed.remove(&id);
                        } else {
                            self.account.revealed.insert(id);
                        }
                    }
                }
                self.account
                    .browser
                    .header(ui, id, &mut self.account.find, &self.link, demo);
            }));
        if !self.account.tools.selected.is_empty() {
            TopBottomPanel::bottom("selection")
                .frame(Frame::NONE.inner_margin(14))
                .show(ctx, |ui| self.account.tools.bar(ui));
            if std::mem::take(&mut self.account.tools.hide_batch) {
                self.account
                    .hidden
                    .extend(self.account.tools.selected.keys().map(|mid| (id, *mid)));
                self.account.tools.clear_selection();
            }
        } else if chat.writable() {
            TopBottomPanel::bottom("compose")
                .show_separator_line(false)
                .resizable(false)
                .frame(Frame::NONE.inner_margin(Margin {
                    left: inset,
                    right: inset,
                    top: 12,
                    bottom: 40,
                }))
                .show(ctx, |ui| {
                    column(ui, extra, |ui| self.composer(ui, id, chat.channel))
                });
        }
        let query = self.account.find.clone().unwrap_or_default().to_lowercase();
        let remote = self.account.browser.rows().is_some();
        let context = self.account.browser.context();
        let looking = !query.is_empty() || remote;
        let center = self.account.browser.center.take();
        if let Some(mid) = center {
            self.account.browser.flash = Some((mid, Instant::now()));
        }
        let flash = self.account.browser.flash;
        let mut located = false;
        let mut photo = None;
        let mut movie = None;
        let mut download = None;
        let mut destination = None;

        let mut earlier = None;
        let mut reply = None;
        let mut edit = None;
        let mut repeat = None;
        let mut author = None;
        let mut action = None;
        let mut forward = None;
        let mut hide = None;
        CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(inset, 6)))
            .show(ctx, |ui| column(ui,extra,|ui|{
                ScrollArea::vertical()
                    .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .id_salt(("messages", id, &query,remote,context))
                    .auto_shrink(false)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        let Some(rows) = self.account.browser.rows().or_else(||self.account.messages.get(&id)) else {
                            return;
                        };
                        ui.add_space(6.);
                        if !demo
                            && if remote{self.account.browser.older()&&!self.account.browser.busy()}else{!self.account.exhausted}
                            && let Some(m) = rows.first()
                        {
                            ui.vertical_centered(|ui| {
                                if ui
                                    .add_enabled(self.pending.is_none(), Button::new(crate::lang::t("Earlier","Ранее")))
                                    .clicked()
                                {
                                    earlier = Some(m.id);
                                }
                            });
                        }
                        let visible = |m: &Bubble| {
                            if self.account.hidden.contains(&(id, m.id)) {
                                return false;
                            }
                            self.account.revealed.contains(&id)
                                || !filtered(
                                    self.pattern.as_ref(),
                                    self.prefs.reversed,
                                    m.own,
                                    &m.text,
                                )
                        };
                        let mut day = "";
                        let groups=attachments::groups(rows.iter().filter(|m| {
                            visible(m)
                                && (remote || query.is_empty() || m.text.to_lowercase().contains(&query))
                        }));
let empty=groups.is_empty();
for group in groups{
let m=*group.iter().find(|m|!m.text.is_empty()&&m.text!=crate::lang::t("Photo","Фотография")).unwrap_or(&group[0]);
if !m.day.is_empty() && day != m.day {
                                day = &m.day;
                                let (band, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 24.),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    Rect::from_center_size(band.center(), vec2(100., 24.)),
                                    12,
                                    tint(24, 25, 32, 118),
                                );
                                label(
                                    ui.painter(),
                                    band.center(),
                                    Align2::CENTER_CENTER,
                                    day,
                                    12.,
                                    false,
                                    INK,
                                );
                                ui.add_space(6.);
                            }
                            let width = (ui.available_width() * 0.68).min(540.);
                            let right=chat.right_aligned(m.own);
                            let layout = if right {
                                Layout::right_to_left(Align::Min)
                            } else {
                                Layout::left_to_right(Align::Min)
                            };
                            ui.with_layout(layout, |ui| {
                                let fill = if m.deleted && self.prefs.dim_deleted {
                                    tint(32, 32, 38, 92)
                                } else if right && classic {
                                    tint(130, 105, 227, 245)
                                } else if right {
                                    tint(24, 50, 72, 152)
                                } else {
                                    tint(5, 11, 20, 121)
                                };
                                let mut hovered_link=None;
                                let mut hovered_photo=false;let mut hovered_mid=m.id;let mut hovered_file=false;
                                let mut quoted=None;
let body=Frame::NONE
                                    .fill(fill)
                                    .corner_radius(self.prefs.message_radius)
                                    .inner_margin(Margin::symmetric(10, 5))
                                    .show(ui, |ui| {
                                        ui.with_layout(
                                            Layout::top_down(if right {
                                                Align::Max
                                            } else {
                                                Align::Min
                                            }),
                                            |ui| {
                                                ui.set_max_width(width);
                                                ui.spacing_mut().item_spacing.y = 1.;
                                                if chat.group && !m.own && !m.sender.is_empty() {
                                                    ui.label(
                                                        RichText::new(
                                                            self.prefs.display(&m.sender),
                                                        )
                                                        .font(font(14., true))
                                                        .color(self.prefs.accent()),
                                                    );
                                                }
                                                if m.deleted {
                                                    ui.colored_label(
                                                        Color32::from_rgb(255, 169, 138),
                                                        if self.prefs.deleted_label.trim().is_empty(){lang::t("Deleted · Local copy","Удалено · локальная копия").to_owned()}else{format!("{} · {}",self.prefs.deleted_label,lang::t("Local copy","Локальная копия"))},
                                                    );
                                                }
                                                if let Some(mid) = m.reply {
                                                    let quote = rows
                                                        .iter()
                                                        .find(|r| r.id == mid && visible(r))
                                                        .map(|r|links::preview(&r.text,&r.entities)).unwrap_or_else(||crate::lang::t("Replying to message","Ответ на сообщение").into());
let quote_hit=ui.label(RichText::new(format!("│  {}",snippet(&self.prefs.display(&quote),48))).size(13.).color(self.prefs.accent()));
if quote_hit.contains_pointer(){quoted=Some(mid);ui.ctx().set_cursor_icon(CursorIcon::PointingHand);}
                                                }
                                                let mut lookup=|mid:i32,visible:bool|{let key=(id,mid);let cached=self.account.previews.get(&key);if visible&&!demo&&cached.is_none()&&self.account.loading.len()<3&&self.account.loading.insert(key){let _=self.link.tx.send(Request::Preview(id,mid));}self.account.photos.get(&key).or_else(||cached.and_then(Option::as_ref)).cloned()};
if let Some(p)=&m.poll{
if let Some(options)=polls::render(ui,p,id,m.id,width,!demo&&!m.deleted&&self.pending.is_none()){action=Some((m.id,network::Action::Vote(options)));}
}else if let Some(sticker)=&m.sticker {
    self.account.stickers.draw(ui,&self.link,sticker,width.min(177.),false);
}else if let Some(clip)=m.clip{
let visible=ui.is_rect_visible(Rect::from_min_size(ui.cursor().min,vec2(width,width*1.5)));
let preview=lookup(m.id,visible);
hovered_file=cinema::tile(ui,width,clip,preview.as_ref(),m.bytes);
}else if let Some(a)=&m.audio{
if audio::render(ui,a,id,m.id,width,&mut self.account.player,!demo&&self.pending.is_none()&&self.account.call.is_none()){audio_request=Some((m.id,a.title.clone()));}
}else if let Some(g)=&m.gift {
let (r,_)=ui.allocate_exact_size(vec2(width.min(232.),156.),Sense::hover());
g.paint(ui,r,&mut self.account.picker,&self.link,None,None);
if ui.rect_contains_pointer(r){ui.ctx().set_cursor_icon(CursorIcon::PointingHand);}
}else if group.len()>1{if let Some(mid)=attachments::album(ui,width,&group,&mut lookup){hovered_photo=true;hovered_mid=mid;}}else if m.photo&&m.concealed{let(r,response)=ui.allocate_exact_size(vec2(width.min(292.),150.),Sense::hover());attachments::spoiler(ui,r);hovered_photo=response.contains_pointer();}else if m.filename.is_some(){(hovered_photo,hovered_file)=attachments::file(ui,m,width,&mut lookup);}else if m.photo {
                                                    if demo {
                                                        landscape(ui, width.min(300.));
                                                    } else {
                                                        let key = (id, m.id);
                                                        let cached = self.account.previews.get(&key);
                                                        if let Some(img) = self
                                                            .account
                                                            .photos
                                                            .get(&key)
                                                            .or_else(|| cached.and_then(Option::as_ref))
                                                        {
                                                            let response = ui.add(
                                                                Image::new(img)
                                                                    .max_width(width.min(360.))
                                                                    .max_height(310.)
                                                                    .corner_radius(12),
                                                            );
                                                            hovered_photo = response.contains_pointer();
                                                        } else {
                                                            let (r, response) = ui.allocate_exact_size(vec2(width.min(292.), 174.), Sense::hover());
                                                            hovered_photo = response.contains_pointer();
                                                            ui.painter().rect_filled(r, 12, white(16));
                                                            let caption = if cached.is_some() {
                                                                crate::lang::t("Show photo","Показать фото")
                                                            } else {
                                                                crate::lang::t("Photo  ·  Loading…","Фото  ·  Загрузка…")
                                                            };
                                                            label(
                                                                ui.painter(),
                                                                r.center(),
                                                                Align2::CENTER_CENTER,
                                                                caption,
                                                                14.,
                                                                false,
                                                                DIM,
                                                            );
                                                            if cached.is_none()
                                                                && ui.is_rect_visible(r)
                                                                && self.account.loading.len() < 3
                                                                && self.account.loading.insert(key)
                                                            {
                                                                let _ = self.link.tx.send(Request::Preview(id, m.id));
                                                            }
                                                        }
                                                        if hovered_photo {
                                                            ui.ctx().set_cursor_icon(CursorIcon::ZoomIn);
                                                        }

                                                    }
                                                }
                                                if m.poll.is_none()&&m.sticker.is_none()&&!m.text.is_empty()
                                                    && !(m.photo && m.text == crate::lang::t("Photo","Фотография")) && !(m.filename.is_some() && m.text==crate::lang::t("File","Файл"))
                                                {
                                                    for caption in &group {
    if !caption.text.is_empty() && !(caption.photo && caption.text==crate::lang::t("Photo","Фотография"))
        && let Some(link)=links::formatted(ui,&self.prefs.display(&caption.text),self.prefs.size,&caption.entities,(id,caption.id)){
        hovered_link=Some(link);
    }
}
                                                }
                                                if !m.deleted
                                                    && !m.reactions.is_empty()
                                                    && self.prefs.show_reactions(&chat)
                                                {
                                                    ui.add_space(3.);
                                                    ui.label(
                                                        RichText::new(&m.reactions)
                                                            .size(14.)
                                                            .color(self.prefs.accent()),
                                                    );
                                                }
                                                let time = format!(
                                                    "{}{}",
                                                    if m.edited {
                                                        self.prefs.edit_label.as_str()
                                                    } else {
                                                        ""
                                                    },
                                                    if self.prefs.seconds && !m.seconds.is_empty() {
                                                        format!("{}:{}", m.time, m.seconds)
                                                    } else {
                                                        m.time.clone()
                                                    }
                                                );
                                                let views=m.meta.as_ref().and_then(|x|x.views).map(details::compact);
                                                let time_width=ui.painter().layout_no_wrap(time.clone(),font(11.5,false),DIM).size().x;
                                                let tick=activity::receipt(&chat,m.own&&!m.deleted,group.iter().map(|b|b.id).max().unwrap_or(m.id));let padding=if tick.is_some(){21.}else{0.};
                                                let w = ui.min_rect().width().max(time_width+padding+if views.is_some(){72.}else{5.}).max(42.);
                                                let (r, _) = ui.allocate_exact_size(
                                                    vec2(w, 15.),
                                                    Sense::hover(),
                                                );
                                                if let Some(read)=tick{activity::tick(ui.painter(),r.right_center()-vec2(8.,0.),read,self.prefs.accent());}
                                                let stamp=r.right_center()-vec2(padding,0.);
                                                if let Some(count)=views{details::views(ui.painter(),stamp-vec2(time_width+8.,0.),&count);}
                                                label(
                                                    ui.painter(),
                                                    stamp,
                                                    Align2::RIGHT_CENTER,
                                                    time,
                                                    11.5,
                                                    false,
                                                    DIM,
                                                );
                                            },
                                        );
                                    });
let mut hit=body.response.rect;
if m.poll.is_some()||m.audio.is_some(){hit.min.y=hit.max.y-20.;}
let bubble_response=ui.interact(hit,Id::new(("menu",id,m.id)),Sense::click());
if group.iter().any(|b|Some(b.id)==center){bubble_response.scroll_to_me(Some(Align::Center));located=true;}
if let Some((mid,t))=flash && group.iter().any(|b|b.id==mid) && t.elapsed().as_secs_f32()<1.6{
ui.painter().rect_stroke(body.response.rect.expand(2.),12,Stroke::new(1.5_f32,self.prefs.accent().gamma_multiply((1.-t.elapsed().as_secs_f32()/1.6).max(0.))),StrokeKind::Outside);ctx.request_repaint();}

                                if group.iter().any(|b|self.account.tools.selected.contains_key(&b.id)){ui.painter().rect_stroke(body.response.rect.expand(2.),12,Stroke::new(1.5_f32,self.prefs.accent()),StrokeKind::Outside);}
if bubble_response.clicked()&&!self.account.tools.selected.is_empty(){if let Some(b)=group.iter().find(|b|b.id==hovered_mid&&b.selectable&&!b.deleted&&b.id>0){self.account.tools.toggle_row(b);}}else if bubble_response.clicked() {
                                    if quoted.is_some(){jump=quoted;}else if let Some(g)=&m.gift{self.account.gifts=Some(gifts::Gallery::one(*g.clone()));}else if hovered_file&&let Some(v)=m.clip{movie=Some((m.id,v.animated));}else if hovered_file{download=Some((m.id,m.filename.clone().unwrap_or_default()));}else if hovered_photo{photo=Some(hovered_mid);
                                    } else if hovered_link.is_some() {
                                        destination = hovered_link;
} else if looking&&!context{jump=Some(m.id);
                                    }
                                }
                                let popup_id=Id::new(("photo-menu",id,m.id));
if bubble_response.secondary_clicked(){ctx.data_mut(|d|d.insert_temp(popup_id,hovered_mid));}
let popup_mid=ctx.data(|d|d.get_temp::<i32>(popup_id)).unwrap_or(m.id);
Popup::context_menu(&bubble_response)
                                    .frame(Frame::NONE)
                                    .show(|ui| {
                                        present::popup(
                                            ui,
                                            (
                                                self.prefs.menu_color,
                                                self.prefs.menu_alpha,
                                                self.prefs.menu_blur,
                                            ),
                                            |ui| {
                                                use crate::message_menu::{row, sub};
                                                use network::Action;
                                                if !demo && !m.deleted && self.prefs.show_reactions(&chat) {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 3.;
                                                        ui.spacing_mut().button_padding=vec2(4.,4.);
                                                        for emoji in ["👍", "❤", "🔥", "😁", "👏", "👎"] {
                                                            if ui
                                                                .add_enabled(
                                                                    self.pending.is_none(),
                                                                    Button::new(RichText::new(emoji).size(23.))
                                                                        .min_size(vec2(30., 34.))
                                                                        .corner_radius(12),
                                                                )
                                                                .clicked()
                                                            {
                                                                action = Some((m.id, Action::Reaction(Some(reactions::standard(emoji)))));
                                                                ui.close();
                                                            }
                                                        }if icon(ui,"right",crate::lang::t("All reactions","Все реакции"),false){self.account.picker.target=Some((id,m.id));ui.close();}
});
if !m.reactions.is_empty()
                                                        && ui
                                                            .add_enabled(self.pending.is_none(), Button::new(crate::lang::t("Remove my reactions","Убрать мои реакции")))
                                                            .clicked()
                                                    {
                                                        action = Some((m.id, Action::Reaction(None)));
                                                        ui.close();
                                                    }
                                                    ui.separator();
                                                }
                                                if !demo&&let Some(b)=group.iter().find(|b|b.id==popup_mid&&b.selectable&&!b.deleted&&b.id>0)&&row(ui,"copy",if self.account.tools.selected.contains_key(&popup_mid){lang::t("Deselect","Снять выделение")}else{lang::t("Select","Выбрать")}).clicked(){self.account.tools.toggle_row(b);ui.close();}
if !demo&&group.iter().any(|b|b.id==popup_mid&&b.own&&!b.deleted&&b.id>0)&&row(ui,"clear",lang::t("Delete message","Удалить сообщение")).clicked(){self.account.tools.panel=Some(suite::Panel::Delete(vec![popup_mid]));ui.close();}
if !m.deleted && chat.writable() && row(ui, "reply", crate::lang::t("Reply","Ответить")).clicked() {
                                                    reply = Some(m.id);
                                                    ui.close();
                                                }
                                                if looking&&!context&&row(ui,"reply",crate::lang::t("Show in chat","Показать в чате")).clicked(){jump=Some(m.id);ui.close();}
if (chat.channel||chat.group)&&!chat.username.is_empty()&&!m.deleted&&popup_mid>0&&row(ui,"link",lang::t("Copy message link","Копировать ссылку на сообщение")).clicked(){ctx.copy_text(format!("https://t.me/{}/{}",chat.username,popup_mid));ui.close();}
if m.clip.is_some()&&!demo&&row(ui,"save",lang::t("Save video…","Сохранить видео…")).clicked(){download=Some((m.id,m.filename.clone().unwrap_or_else(||"video.mp4".into())));ui.close();}
if m.photo&&!demo&&!m.deleted && row(ui,"copy",crate::lang::t("Copy photo","Копировать фото")).clicked(){copy_photo=Some(popup_mid);ui.close();}
if (!m.photo||(!m.text.is_empty()&&m.text!=crate::lang::t("Photo","Фотография")&&m.text!=crate::lang::t("File","Файл"))) && row(ui, "copy", if m.photo{crate::lang::t("Copy caption","Копировать подпись")}else{crate::lang::t("Copy","Копировать")}).clicked() {
                                                    ctx.copy_text(m.text.clone());
                                                    ui.close();
                                                }
                                                if let Some(name) = &m.filename
                                                    && row(ui, "copy", crate::lang::t("File name","Имя файла")).clicked()
                                                {
                                                    ctx.copy_text(name.clone());
                                                    ui.close();
                                                }
                                                if !demo && !m.deleted {
                                                    ui.add_enabled_ui(self.pending.is_none(), |ui| {
                                                        sub(ui, "lang", crate::lang::t("Translate","Перевести"), |ui| {
                                                            for (lang, name) in [
                                                                ("ru", "Русский"),
                                                                ("en", "English"),
                                                                ("uk", "Українська"),
                                                                ("de", "Deutsch"),
                                                                ("es", "Español"),
                                                            ] {
                                                                if ui.button(name).clicked() {
                                                                    action = Some((m.id, Action::Translate(lang)));
                                                                    ui.close();
                                                                }
                                                            }
                                                        });
                                                        if row(ui, "send", crate::lang::t("Forward","Переслать")).clicked() {
                                                            forward = Some(m.id);
                                                            ui.close();
                                                        }
                                                        if !chat.own_dialog && row(ui, "save", crate::lang::t("Save to Saved Messages","В Избранное")).clicked() {
                                                            action = Some((m.id, Action::Save));
                                                            ui.close();
                                                        }
                                                        sub(
                                                            ui,
                                                            "pin",
                                                            if m.pinned {
                                                                crate::lang::t("Unpin","Открепить")
                                                            } else {
                                                                crate::lang::t("Pin","Закрепить")
                                                            },
                                                            |ui| {
                                                                ui.weak(crate::lang::t("Change the pinned message for this chat?","Изменить закрепление для чата?"));
                                                                if ui.button(crate::lang::t("Confirm","Подтвердить")).clicked() {
                                                                    action = Some((m.id, Action::Pin(!m.pinned)));
                                                                    ui.close();
                                                                }
                                                            },
                                                        );
                                                    });
                                                }
                                                if !m.deleted && chat.writable() && (m.own || chat.edit_messages) && (m.retainable || m.meta.as_ref().is_some_and(|x|x.has_caption)) && row(ui, "edit", crate::lang::t("Edit","Изменить")).clicked()
                                                {
                                                    edit = Some((m.id, m.text.clone()));
                                                    ui.close();
                                                }
                                                ui.separator();
                                                if let Some(edits) = self.account.archive.edits(id, m.id) {
                                                    sub(ui, "history", crate::lang::t("Edit history","История правок"), |ui| {
                                                        ui.set_max_width(320.);
                                                        ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                                                            for (index, text) in edits.iter().enumerate().rev() {
                                                                ui.weak(crate::localized!("Version {}","Версия {}", index + 1));
                                                                ui.add(Label::new(text.as_str()).wrap());
                                                                ui.separator();
                                                            }
                                                        });
                                                    });
                                                }

                                                sub(ui, "history", crate::lang::t("More","Ещё"), |ui| {
                                                    if let Some(selected)=group.iter().find(|m|m.id==popup_mid)
                                                        && let Some(meta)=&selected.meta{
                                                        if !self.prefs.streamer && row(ui,"device",lang::t("Message details","О сообщении")).clicked(){
                                                            self.account.details=Some(details::Card::new(id,selected,meta));ui.close();
                                                        }
                                                        if chat.group && !demo && !selected.deleted && let Some(sender)=meta.sender.filter(|v|*v>0)
                                                            && row(ui,"user",lang::t("Messages by author","Сообщения автора")).clicked(){
                                                            author=Some((sender,selected.id,selected.sender.clone()));ui.close();
                                                        }
                                                    }
                                                    if row(ui, "id", crate::lang::t("Copy ID","Копировать ID")).clicked() {
                                                        ctx.copy_text(m.id.to_string());
                                                        ui.close();
                                                    }
                                                    if !m.deleted
                                                        && chat.writable()
                                                        && m.retainable
                                                        && row(ui, "edit", crate::lang::t("Copy to draft","Повторить в черновике")).clicked()
                                                    {
                                                        repeat = Some(m.text.clone());
                                                        ui.close();
                                                    }
                                                    if row(ui, "hide", crate::lang::t("Hide until restart","Скрыть до перезапуска")).clicked() {
                                                        hide = Some(m.id);
                                                        ui.close();
                                                    }
                                                });

                                            },
                                        );
                                    });
                            });
                        }
                        if context&&self.account.browser.newer&&let Some(last)=rows.last()&&ui.add_enabled(!self.account.browser.busy(),Button::new(crate::lang::t("Later","Позже"))).clicked(){later=Some(last.id);}
if empty&&!self.account.browser.busy() {
                            ui.vertical_centered(|ui| {
                                ui.label(if query.is_empty() {
                                    crate::lang::t("No messages","Нет сообщений")
                                } else {
                                    crate::lang::t("Nothing found","Ничего не найдено")
                                });
                            });
                        }
                        ui.add_space(4.);
                    });
            }));
        if center.is_some() && !located {
            self.account.notice = Some((
                Instant::now(),
                crate::lang::t(
                    "Message hidden or unavailable",
                    "Сообщение скрыто или недоступно",
                ),
            ));
        }
        if let Some(mid) = jump {
            if !remote
                && self
                    .account
                    .messages
                    .get(&id)
                    .is_some_and(|v| v.iter().any(|m| m.id == mid))
            {
                self.account.find = None;
                self.account.browser = Default::default();
                self.account.browser.center = Some(mid);
            } else if !demo {
                self.account
                    .browser
                    .request(id, browse::Mode::Around(mid), &self.link);
            }
            ctx.request_repaint();
        }
        if let Some(mid) = later {
            self.account
                .browser
                .request(id, browse::Mode::After(mid), &self.link);
        }
        if let Some((mid, animated)) = movie {
            self.play_video(ctx, id, cinema::Source::Message(mid), animated);
        }
        if let Some(mid) = copy_photo {
            self.copy_photo(id, mid);
        }
        if let Some((mid, title)) = audio_request {
            self.request(Request::Play(id, mid, title));
        }
        if let Some(target) = destination {
            match target {
                links::Target::Post(name, mid) if !demo => {
                    self.account.post = Some((name.clone(), mid));
                    self.account.resolve = Some(name);
                    ctx.request_repaint();
                }
                links::Target::Chat(name) if !demo => {
                    self.account.post = None;
                    self.account.resolve = Some(name);
                    ctx.request_repaint();
                }
                links::Target::Gift(slug) if !demo => {
                    self.account.gifts = Some(gifts::Gallery::link(slug))
                }
                links::Target::Confirm(url) => links::confirm(ctx, url),
                links::Target::Reveal(token) => links::reveal(ctx, token),
                links::Target::Url(url) => ctx.open_url(OpenUrl::new_tab(url)),
                _ => {}
            }
        }
        if let Some((sender, mid, name)) = author {
            self.account.find = Some(String::new());
            self.account
                .browser
                .by_author(id, sender, mid, name, &self.link);
        }
        if let Some(text) = repeat {
            let d = self.account.drafts.entry(id).or_default();
            if d.edit.is_none() {
                if !d.text.is_empty() {
                    d.text.push('\n');
                }
                d.text.push_str(&text);
            } else {
                self.error =
                    crate::lang::t("Finish editing first.", "Сначала завершите редактирование.")
                        .into();
            }
        }
        if let Some(mid) = forward {
            self.account.forward = Some((id, mid, String::new(), None));
        }
        if let Some(mid) = hide {
            self.account.hidden.insert((id, mid));
        }
        if let Some((mid, action)) = action {
            self.request(Request::MessageAction(id, mid, action));
        }
        if let Some(mid) = earlier {
            if remote {
                self.account.browser.earlier(id, mid, &query, &self.link);
            } else {
                self.request(Request::History(id, mid, false));
            }
        }
        if let Some((mid, name)) = download
            && !demo
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name(
                    std::path::Path::new(&name)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|s| !s.contains(':'))
                        .unwrap_or("file.bin"),
                )
                .save_file()
        {
            let _ = self.link.tx.send(Request::Download(id, mid, path));
        }
        if let Some(mid) = photo {
            self.open_photo(id, mid);
        }
        if let Some(mid) = reply {
            if self
                .account
                .drafts
                .get(&id)
                .is_some_and(|d| d.edit.is_some())
            {
                self.account.finish_edit(id);
            }
            ctx.memory_mut(|m| m.request_focus(Id::new(("compose", id))));
            let d = self.account.drafts.entry(id).or_default();
            d.reply = Some(mid);
            d.edit = None;
        }
        if let Some((mid, text)) = edit {
            self.account.begin_edit(id, mid, text);
            ctx.memory_mut(|m| m.request_focus(Id::new(("editing", id, mid))));
        }
    }

    fn composer(&mut self, ui: &mut Ui, id: i64, channel: bool) {
        let active_edit = self.account.drafts.get(&id).and_then(|d| d.edit);
        if active_edit.is_none()
            && !self.settings
            && self.account.profile.is_none()
            && self.account.find.is_none()
            && self.pending.is_none()
            && self
                .account
                .drafts
                .get(&id)
                .is_none_or(|d| d.text.is_empty() && !d.has_attachment() && d.reply.is_none())
            && ui.memory(|m| m.has_focus(Id::new(("compose", id))))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp))
            && let Some(m) = self.account.messages.get(&id).and_then(|rows| {
                rows.iter()
                    .rev()
                    .find(|m| m.own && !m.deleted && m.retainable && !m.text.is_empty())
            })
        {
            let mid = m.id;
            let text = m.text.clone();
            self.account.begin_edit(id, mid, text);
            ui.memory_mut(|mem| mem.request_focus(Id::new(("editing", id, mid))));
        }
        let mut cancel_edit = false;
        let draft = self.account.drafts.entry(id).or_default();
        let busy = matches!(self.pending, Some(Request::Send(..)));
        let mut submit = false;
        let mut record = false;
        if !busy
            && draft.edit.is_none()
            && self.account.recording.is_none()
            && !self.settings
            && self.account.profile.is_none()
            && let Some(files) = ui.input(|i| {
                (!i.raw.dropped_files.is_empty()).then(|| {
                    i.raw
                        .dropped_files
                        .iter()
                        .map(|f| f.path.clone())
                        .collect::<Option<Vec<_>>>()
                        .unwrap_or_default()
                })
            })
            && let Err(e) = outbox::drop_files(draft, files)
        {
            self.error = e.to_string();
        }
        ui.add_enabled_ui(!busy, |ui| {
            let accent = self.prefs.accent();
            if let Some(mid) = draft.edit.or(draft.reply) {
                let original = self
                    .account
                    .messages
                    .get(&id)
                    .and_then(|v| v.iter().find(|m| m.id == mid))
                    .or_else(|| {
                        self.account
                            .browser
                            .rows()
                            .and_then(|v| v.iter().find(|m| m.id == mid))
                    });
                let body = original
                    .map(|m| links::preview(&m.text, &m.entities))
                    .unwrap_or_else(|| format!("#{mid}"));
                let title = if draft.edit.is_some() {
                    lang::t("Editing message", "Редактирование").to_owned()
                } else if let Some(m) = original
                    && !m.sender.is_empty()
                {
                    format!("{} · {}", lang::t("Reply", "Ответ"), m.sender)
                } else {
                    lang::t("Reply", "Ответ").to_owned()
                };
                if drafts::strip(
                    ui,
                    if draft.edit.is_some() {
                        "edit"
                    } else {
                        "reply"
                    },
                    &title,
                    &body,
                    accent,
                ) {
                    if draft.edit.is_some() {
                        cancel_edit = true;
                    } else {
                        draft.reply = None;
                    }
                }
            }
            if draft.has_attachment()
                && drafts::strip(
                    ui,
                    "file",
                    lang::t("Attachment", "Вложение"),
                    &if let Some(f) = &draft.file {
                        f.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string()
                    } else if let Some(sticker) = &draft.sticker {
                        sticker.title()
                    } else if let Some(voice) = &draft.voice {
                        voice.title()
                    } else if draft.pasted.is_some() {
                        lang::t("Clipboard photo", "Фото из буфера").to_owned()
                    } else {
                        format!("{} · {}", lang::t("Photos", "Фото"), draft.photos.len())
                    },
                    accent,
                )
            {
                draft.detach();
            }
            self.account
                .photo_strip
                .draw(ui, draft, self.prefs.streamer);
            Frame::NONE
                .corner_radius(self.prefs.curve.min(11))
                .fill(tint(5, 11, 21, 207))
                .inner_margin(Margin::symmetric(7, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if self.prefs.show_attach && draft.edit.is_none() {
                            let (r, button) =
                                ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
                            glyph(ui.painter(), r.center(), "plus", INK);
                            Popup::menu(&button).frame(Frame::NONE).show(|ui| {
                                present::popup(
                                    ui,
                                    (
                                        self.prefs.menu_color,
                                        self.prefs.menu_alpha,
                                        self.prefs.menu_blur,
                                    ),
                                    |ui| {
                                        if message_menu::row(ui, "file", lang::t("File", "Файл"))
                                            .clicked()
                                        {
                                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                                draft.detach();
                                                draft.file = Some(path);
                                            }
                                            ui.close();
                                        }
                                        if message_menu::row(
                                            ui,
                                            "photo",
                                            lang::t("Photo or album", "Фото или альбом"),
                                        )
                                        .clicked()
                                        {
                                            if let Some(paths) = rfd::FileDialog::new()
                                                .add_filter("JPEG / PNG", &["jpg", "jpeg", "png"])
                                                .pick_files()
                                                && let Err(e) = outbox::drop_files(draft, paths)
                                            {
                                                self.error = e.to_string();
                                            }
                                            ui.close();
                                        }
                                        if message_menu::row(
                                            ui,
                                            "copy",
                                            lang::t("Paste photo", "Вставить фото"),
                                        )
                                        .clicked()
                                        {
                                            if suite::paste(draft).is_err() {
                                                self.error = lang::t(
                                                    "No usable photo in clipboard",
                                                    "Нет подходящего фото в буфере",
                                                )
                                                .into();
                                            }
                                            ui.close();
                                        }
                                    },
                                )
                            });
                        }
                        if draft.edit.is_none()
                            && ui.memory(|m| m.has_focus(Id::new(("compose", id))))
                            && ui.input(|i| {
                                i.modifiers.ctrl
                                    && i.key_pressed(Key::V)
                                    && !i
                                        .events
                                        .iter()
                                        .any(|e| matches!(e, eframe::egui::Event::Paste(_)))
                            })
                        {
                            let _ = suite::paste(draft);
                        }
                        let w = (ui.available_width() - 96.).max(46.);
                        let editor = draft.edit.map_or_else(
                            || Id::new(("compose", id)),
                            |mid| Id::new(("editing", id, mid)),
                        );
                        let enter = ui.memory(|m| m.has_focus(editor))
                            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                        if let Some(card) = &draft.sticker {
                            ui.allocate_ui(vec2(w, 60.), |ui| {
                                self.account.stickers.draw(ui, &self.link, card, 60., false);
                            });
                            ui.add_space(34.);
                        } else {
                            ScrollArea::vertical()
                                .id_salt("input")
                                .min_scrolled_height(0.)
                                .max_height(100.)
                                .max_width(w)
                                .show(ui, |ui| {
                                    rich::editor(ui, draft, editor, w, channel, &self.prefs);
                                });
                            self.account.stickers.button(
                                ui,
                                &self.link,
                                draft,
                                editor,
                                &self.prefs,
                                self.account.stage == Stage::Chats,
                            );
                        }
                        if draft.text.trim().is_empty()
                            && !draft.has_attachment()
                            && draft.edit.is_none()
                            && self.account.stage == Stage::Chats
                            && self.account.call.is_none()
                            && self.account.recording.is_none()
                        {
                            record = icon(
                                ui,
                                "mic",
                                lang::t("Record a voice message", "Записать голосовое сообщение"),
                                false,
                            );
                            return;
                        }
                        let (r, response) =
                            ui.allocate_exact_size(Vec2::splat(38.), Sense::click());
                        ui.painter().circle_filled(
                            r.center(),
                            18.,
                            if draft.valid() {
                                self.prefs.accent()
                            } else {
                                white(25)
                            },
                        );
                        let c = r.center();
                        let s = Stroke::new(2.0_f32, if draft.valid() { DEEP } else { DIM });
                        ui.painter()
                            .line_segment([c + vec2(0., 8.), c - vec2(0., 8.)], s);
                        ui.painter().add(Shape::line(
                            vec![c + vec2(-7., -1.), c - vec2(0., 8.), c + vec2(7., -1.)],
                            s,
                        ));
                        let mut delayed = None;
                        if self.account.stage == Stage::Chats
                            && draft.edit.is_none()
                            && draft.valid()
                        {
                            Popup::context_menu(&response)
                                .frame(Frame::NONE)
                                .show(|ui| {
                                    present::popup(
                                        ui,
                                        (
                                            self.prefs.menu_color,
                                            self.prefs.menu_alpha,
                                            self.prefs.menu_blur,
                                        ),
                                        |ui| {
                                            let mins = &mut self.account.tools.minutes;
                                            if *mins == 0 {
                                                *mins = 30;
                                            }
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    DragValue::new(mins)
                                                        .range(1..=525600)
                                                        .suffix(lang::t(" min", " мин")),
                                                );
                                                if ui
                                                    .button(lang::t("Schedule", "Отложить"))
                                                    .clicked()
                                                {
                                                    delayed = Some(*mins * 60);
                                                    ui.close();
                                                }
                                            });
                                            ui.separator();
                                            for (secs, caption) in [
                                                (0, crate::lang::t("Silent", "Без звука")),
                                                (60, crate::lang::t("In a minute", "Через минуту")),
                                                (
                                                    900,
                                                    crate::lang::t(
                                                        "In 15 minutes",
                                                        "Через 15 минут",
                                                    ),
                                                ),
                                                (3600, crate::lang::t("In an hour", "Через час")),
                                            ] {
                                                if message_menu::row(
                                                    ui,
                                                    if secs == 0 { "muted" } else { "clock" },
                                                    caption,
                                                )
                                                .clicked()
                                                {
                                                    delayed = Some(secs);
                                                    ui.close();
                                                }
                                            }
                                        },
                                    )
                                });
                        }
                        draft.delay = delayed.unwrap_or(0);
                        draft.silent_once = delayed == Some(0);
                        submit = delayed.is_some()
                            || enter
                            || response
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(crate::lang::t(
                                    "Enter to send. Right-click for silent or scheduled delivery.",
                                    "Enter — отправить. Правая кнопка — без звука или позже.",
                                ))
                                .clicked();
                        if submit {
                            ui.memory_mut(|m| m.request_focus(editor));
                        }
                    });
                });
        });
        if record {
            if let Some(p) = &self.account.player {
                p.sink.pause();
            }
            self.account.recording = Some(voice::Recorder::start(id, ui.ctx().clone()));
        }
        if cancel_edit {
            self.account.finish_edit(id);
            ui.memory_mut(|mem| mem.request_focus(Id::new(("compose", id))));
        } else if submit {
            self.send(id);
        }
    }
}

impl Glasem {
    pub fn message_panels(&mut self, ctx: &Context) {
        if let Some((id, mid, choice)) =
            self.account
                .picker
                .show(ctx, self.pending.is_none(), &self.link)
        {
            self.request(Request::MessageAction(
                id,
                mid,
                network::Action::Reaction(Some(choice)),
            ));
        }
        if let Some(q) = self.account.picker.search.take() {
            let _ = self.link.tx.send(Request::Custom(q));
        }
        let frame = Frame::NONE
            .inner_margin(17)
            .corner_radius(18)
            .fill(tint(22, 25, 34, 252))
            .stroke(Stroke::new(1_f32, white(24)));
        if let Some(text) = &self.account.translation {
            let mut open = true;
            Window::new(crate::lang::t("Telegram translation", "Перевод Telegram"))
                .frame(frame)
                .collapsible(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_width(325.);
                    ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                        ui.label(text);
                    });
                    if ui.button(crate::lang::t("Copy", "Скопировать")).clicked() {
                        ctx.copy_text(text.clone());
                    }
                });
            if !open {
                self.account.translation = None;
            }
        }
        if let Some((id, mid, mut q, mut selected)) = self.account.forward.take() {
            let mut open = true;
            let mut send = None;
            Window::new(crate::lang::t("Forward message", "Переслать сообщение"))
                .frame(frame)
                .collapsible(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.set_width(314.);
                    if let Some(c) = self.account.chats.iter().find(|c| Some(c.id) == selected) {
                        ui.label(crate::lang::t("Recipient", "Получатель"));
                        ui.strong(&c.name);
                        if !c.username.is_empty() {
                            ui.weak(format!("@{}", c.username));
                        }
                        ui.horizontal(|ui| {
                            if ui.button(crate::lang::t("Back", "Назад")).clicked() {
                                selected = None;
                            }
                            if ui
                                .add_enabled(
                                    self.pending.is_none(),
                                    Button::new(crate::lang::t("Send", "Отправить")),
                                )
                                .clicked()
                            {
                                send = Some(c.id);
                            }
                        });
                    } else {
                        ui.add(
                            TextEdit::singleline(&mut q)
                                .hint_text(crate::lang::t("Find chat", "Найти чат")),
                        );
                        let query = q.to_lowercase();
                        ScrollArea::vertical().max_height(330.).show(ui, |ui| {
                            for c in
                                self.account.chats.iter().filter(|c| {
                                    c.writable() && c.name.to_lowercase().contains(&query)
                                })
                            {
                                if ui
                                    .add_sized([300., 34.], Button::new(&c.name).truncate())
                                    .clicked()
                                {
                                    selected = Some(c.id);
                                }
                            }
                        });
                    }
                });
            if let Some(dest) = send {
                self.request(Request::MessageAction(
                    id,
                    mid,
                    network::Action::Forward(dest),
                ));
            } else if open {
                self.account.forward = Some((id, mid, q, selected));
            }
        }
    }
}

// egui's compact Margin is i8 and used to saturate on wide screens.
fn margins(room: f32, limit: u16) -> (i8, f32) {
    let target = ((room - f32::from(limit.clamp(540, 1560))) * 0.5)
        .max((room * 0.124).clamp(23., 127.))
        .min(((room - 330.) * 0.5).max(16.));
    let frame = target.floor().min(127.) as i8;
    (frame, target - f32::from(frame))
}
fn column(ui: &mut Ui, extra: f32, body: impl FnOnce(&mut Ui)) {
    let rect = ui.available_rect_before_wrap();
    let bounds = rect.shrink2(vec2(extra.min((rect.width() - 1.).max(0.) * 0.5), 0.));
    ui.scope_builder(UiBuilder::new().max_rect(bounds), |ui| {
        ui.set_width(bounds.width());
        body(ui);
    });
}
#[test]
fn ultrawide_chat_column_stays_centered() {
    for width in [340., 460., 800., 1220., 1800., 3440.] {
        let (compact, extra) = margins(width, 840);
        let inside = width - 2. * (extra + f32::from(compact));
        assert!((308.0..=840.01).contains(&inside));
        if width > 1200. {
            assert_eq!(inside, 840.);
        }
    }
}
