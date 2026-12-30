use super::{Command, Phase, View};
use crate::{Chat, Glasem, art::*};
use eframe::egui::*;
use std::time::{Duration, Instant};

fn action(ui: &mut Ui, name: &str, color: Color32) -> bool {
    ui.add(
        Button::new(RichText::new(name).color(Color32::WHITE).strong())
            .fill(color)
            .corner_radius(13)
            .min_size(vec2(112., 36.)),
    )
    .clicked()
}
impl Glasem {
    pub fn voice_command(&mut self, cmd: Command) {
        if let Some(tx) = &self.account.voice
            && tx.send(cmd).is_err()
        {
            self.error = crate::lang::t(
                "Call service stopped. Restart Glasem.",
                "Служба звонков остановлена. Перезапустите Glasem.",
            )
            .into();
        }
    }
    pub fn callable(&self, c: &Chat) -> bool {
        self.account.voice.is_some()
            && self.account.call.is_none()
            && c.peer.is_some()
            && c.id > 0
            && !c.channel
            && !c.own_dialog
            && !c.group
            && !c.bot
    }
    pub fn voice_event(&mut self, ctx: &Context, call: Option<View>, message: String) {
        if call.as_ref().is_some_and(|v| v.phase == Phase::Incoming) && self.account.call.is_none()
        {
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                UserAttentionType::Critical,
            ));
            #[cfg(windows)]
            {
                #[link(name = "user32")]
                unsafe extern "system" {
                    fn MessageBeep(kind: u32) -> i32;
                }
                unsafe {
                    MessageBeep(0x40);
                }
            }
        }
        self.account.dial = None;
        if call.is_none() {
            self.account.video_texture = None;
        }
        self.account.call = call;
        self.account.call_notice = (!message.is_empty()).then(|| (Instant::now(), message));
    }
    pub fn call_panel(&mut self, ctx: &Context) {
        let current = self.account.call.clone();
        let confirm = self.account.dial.clone();
        if self
            .account
            .call_notice
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed().as_secs() > 7)
        {
            self.account.call_notice = None;
        }
        if current.is_none() && confirm.is_none() && self.account.call_notice.is_none() {
            return;
        }
        let red = Color32::from_rgb(183, 54, 76);
        let green = Color32::from_rgb(16, 123, 107);
        let secondary = Color32::from_rgb(45, 61, 83);
        let chat = confirm.clone().or_else(|| {
            current
                .as_ref()
                .and_then(|v| self.account.chats.iter().find(|c| c.id == v.peer).cloned())
        });
        let talking = current.as_ref().is_some_and(|v| v.phase == Phase::Talking);
        let mut window = Window::new(crate::lang::t("Voice call", "Голосовой звонок"))
            .id(Id::new(("phone", talking)))
            .order(Order::Foreground)
            .title_bar(false)
            .resizable(false)
            .frame(
                Frame::NONE
                    .corner_radius(22)
                    .inner_margin(18)
                    .fill(tint(16, 26, 42, 255))
                    .stroke(Stroke::new(1_f32, white(24))),
            )
            .auto_sized();
        if talking {
            window = window.default_pos(ctx.content_rect().left_top() + vec2(15., 55.));
        } else {
            window = window.anchor(Align2::CENTER_CENTER, Vec2::ZERO);
        }
        window.show(ctx,|ui|{
            ui.set_width(276.);
            ui.vertical_centered(|ui|{
                if let Some(c)=&chat{
                    let (rect,_)=ui.allocate_exact_size(vec2(58.,58.),Sense::hover());
                    self.portrait(ui,rect.center(),28.,c);
                    ui.add_space(5.);
                    ui.add(Label::new(RichText::new(&c.name).strong().size(18.)).truncate());
                }else if let Some(v)=&current{
                    ui.strong(format!("Telegram · ID {}",v.peer));
                }
                if let Some(c)=confirm{
                    ui.checkbox(&mut self.account.dial_video,crate::lang::t("Video call · Camera off","Видеозвонок · камера выключена"));
                    ui.add_space(7.);
                    ui.label(RichText::new(crate::lang::t("Your mic will turn on when connected. Direct calls may reveal your IP address.","После соединения включится микрофон. При прямой связи собеседник может узнать ваш IP-адрес.")).size(14.).color(DIM));
                    ui.add_space(12.);
                    ui.horizontal(|ui|{
                        ui.add_space(17.);
                        if action(ui,crate::lang::t("Cancel","Отмена"),secondary){self.account.dial=None;}
                        if action(ui,crate::lang::t("Call","Позвонить"),green)&&let Some(peer)=c.peer{
                            self.account.dial=None;
                            self.voice_command(Command::Start(c.id,peer,self.account.dial_video));
                        }
                    });
                }else if let Some(v)=current{
                    let caption=match v.phase{
                        Phase::Incoming=>if v.screen.is_some(){crate::lang::t("Video call · Camera off","Видеозвонок · камера выключена")}else{crate::lang::t("Incoming audio call","Входящий аудиозвонок")}.into(),
                        Phase::Dialing=>crate::lang::t("Calling…","Вызов…").into(),
                        Phase::Ringing=>crate::lang::t("Ringing…","Идут гудки…").into(),
                        Phase::Connecting=>crate::lang::t("Connecting…","Соединение…").into(),
                        Phase::Talking=>{
                            let s=v.started.map_or(0,|t|t.elapsed().as_secs());
                            format!("{} · {:02}:{:02}",if v.muted{crate::lang::t("Microphone muted","Микрофон выключен")}else{crate::lang::t("In call","В разговоре")},s/60,s%60)
                        }
                    };
                    ui.label(RichText::new(caption).color(MINT));
                    if v.phase==Phase::Incoming{ui.add_space(6.);ui.label(RichText::new(crate::lang::t("Answering enables the mic. Your IP address may be visible to the caller.","При ответе включится микрофон. Собеседник может узнать ваш IP-адрес.")).size(14.).color(DIM));}
                    if let Some(screen)=&v.screen && v.phase==Phase::Talking{
screen.render(ui,&mut self.account.video_texture);
if action(ui,if screen.camera{crate::lang::t("Stop camera","Выключить камеру")}else{crate::lang::t("Start camera","Включить камеру")},secondary){self.voice_command(Command::Camera(v.id,!screen.camera));}
}
if !v.emoji.is_empty(){
                        ui.label(RichText::new(v.emoji).size(20.)).on_hover_text(crate::lang::t("Compare these emoji with the other person","Сравните эти эмодзи с собеседником"));
                    }
                    ui.add_space(10.);
                    ui.horizontal(|ui|{
                        ui.add_space(17.);
                        if v.phase==Phase::Incoming{
                            if action(ui,crate::lang::t("Reply","Ответить"),green){self.voice_command(Command::Accept(v.id));}
                        }else if v.id!=0{
                            if action(ui,if v.muted{crate::lang::t("Unmute mic","Вкл. микро")}else{crate::lang::t("Mute mic","Выкл. микро")},secondary){self.voice_command(Command::Mute(v.id,!v.muted));}
                        }else{ui.add_space(112.);}
                        if action(ui,if v.phase==Phase::Incoming{crate::lang::t("Decline","Отклонить")}else{crate::lang::t("End","Завершить")},red){self.voice_command(Command::End(v.id));}
                    });
                    ctx.request_repaint_after(Duration::from_millis(500));
                }else if let Some((_,notice))=&self.account.call_notice{
                    ui.label(notice);
                    if ui.button(crate::lang::t("Close","Закрыть")).clicked(){self.account.call_notice=None;}
                    ctx.request_repaint_after(Duration::from_secs(1));
                }
            });
        });
    }
}
