#pragma once

#include "ayu/ayu_settings.h"
#include "window/themes/window_theme.h"
#include "rpl/rpl.h"
#include <QtCore/QEvent>
#include <QtCore/QPointer>
#include <QtCore/QSettings>
#include <QtGui/QImageReader>
#include <QtGui/QPainter>
#include <QtGui/QPainterPath>
#include <QtWidgets/QWidget>

namespace Glasem {

inline bool Enabled() {
	return AyuSettings::getInstance().glasemGlass();
}

// Cache a bounded, filtered copy of the user's wallpaper. Never sample
// other windows, chat contents or the screen behind a private conversation.
inline const QImage &Wallpaper(int blur) {
	static QImage source;
	static QImage filtered;
	static int lastBlur = -1;
	if (source.isNull()) {
#ifdef Q_OS_WIN
		const auto path = QSettings(
			QStringLiteral("HKEY_CURRENT_USER\\Control Panel\\Desktop"),
			QSettings::NativeFormat).value(QStringLiteral("WallPaper")).toString();
		if (!path.isEmpty() && !path.startsWith(QStringLiteral("\\\\"))
				&& !path.startsWith(QStringLiteral("//"))) {
			QImageReader reader(path);
			const auto size = reader.size();
			if (size.isValid() && !size.isEmpty()) {
				reader.setScaledSize(size.boundedTo(QSize(2560, 1600)) == size
					? size : size.scaled(2560, 1600, Qt::KeepAspectRatio));
				source = reader.read();
			}
		}
#endif
		if (source.isNull()) {
			source = QImage(800, 600, QImage::Format_RGB32);
			QPainter p(&source);
			QLinearGradient gradient(0, 0, 720, 600);
			gradient.setColorAt(0, QColor(71, 108, 136));
			gradient.setColorAt(1, QColor(14, 23, 36));
			p.fillRect(source.rect(), gradient);
		}
	}
	if (!blur) return source;
	if (blur != lastBlur) {
		lastBlur = blur;
		filtered = source.scaled(
			qMax(1, source.width() / blur),
			qMax(1, source.height() / blur),
			Qt::IgnoreAspectRatio,
			Qt::SmoothTransformation);
	}
	return filtered;
}

inline void Paint(QPainter &p, QWidget *widget, QRect clip, bool panel = true) {
	const auto &s = AyuSettings::getInstance();
	const auto &image = Wallpaper(panel ? s.glasemBlur() : 0);
	const auto window = widget->window();
	const auto size = image.size().scaled(window->size(), Qt::KeepAspectRatioByExpanding);
	auto target = QRect(QPoint(), size);
	target.moveCenter(window->rect().center() - widget->mapTo(window, QPoint()));
	p.save();
	p.setClipRect(clip, Qt::IntersectClip);
	p.setRenderHint(QPainter::SmoothPixmapTransform);
	p.drawImage(target, image);
	if (panel) {
		const auto alpha = (s.glasemTint() * 255) / 100;
		p.fillRect(clip, Window::Theme::IsNightMode()
			? QColor(9, 18, 30, alpha)
			: QColor(240, 246, 254, alpha));
	}
	p.restore();
}

// Only paint four small cap widgets. A graphics effect on a complete
// chat would rerasterize videos and the entire message list on each frame.
class Corner final : public QWidget {
public:
	Corner(QWidget *parent, int index) : QWidget(parent), _index(index) {
		setAttribute(Qt::WA_TransparentForMouseEvents);
		setFocusPolicy(Qt::NoFocus);
		parent->installEventFilter(this);
		refresh();
	}
	void refresh() {
		const auto panel = parentWidget();
		const auto r = qMin(AyuSettings::getInstance().glasemRadius(),
			qMin(panel->width(), panel->height()) / 2);
		setVisible(Enabled() && r > 0);
		if (!Enabled() || !r) return;
		setGeometry((_index & 1) ? panel->width() - r : 0,
			(_index & 2) ? panel->height() - r : 0, r, r);
		raise();
		update();
	}
protected:
	bool eventFilter(QObject *, QEvent *event) override {
		if (event->type() == QEvent::Resize || event->type() == QEvent::Show) {
			refresh();
		}
		return false;
	}
	void paintEvent(QPaintEvent *) override {
		QPainter p(this);
		p.setRenderHint(QPainter::Antialiasing);
		QPainterPath outside;
		outside.addRect(QRectF(rect()));
		outside.addEllipse(QPointF((_index & 1) ? 0 : width(),
			(_index & 2) ? 0 : height()), width(), height());
		p.setClipPath(outside);
		Paint(p, this, rect(), false);
	}
private:
	const int _index;
};

inline void Decorate(QWidget *panel, rpl::lifetime &lifetime) {
	for (auto i = 0; i != 4; ++i) {
		const auto corner = QPointer<Corner>(new Corner(panel, i));
		const auto &settings = AyuSettings::getInstance();
		rpl::combine(settings.glasemGlassValue(), settings.glasemRadiusValue()
		) | rpl::on_next([corner](bool, int) {
			if (corner) corner->refresh();
		}, lifetime);
	}
}

} // namespace Glasem
