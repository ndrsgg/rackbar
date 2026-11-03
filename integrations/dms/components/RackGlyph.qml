import QtQuick
import qs.Common

// The Rackbar mark from Brand/menubar.svg: three rack units with their LEDs
// knocked out. A problem cuts a notch into the top unit and sets a badge in
// it — the same glyph as the macOS menu bar, drawn on its 18-unit grid.
Canvas {
    id: root

    property real size: 18
    property color color: Theme.widgetIconColor
    property color badgeColor: Theme.error
    property bool problem: false

    width: size
    height: size
    antialiasing: true

    onColorChanged: requestPaint()
    onBadgeColorChanged: requestPaint()
    onProblemChanged: requestPaint()
    onSizeChanged: requestPaint()

    onPaint: {
        const ctx = getContext("2d");
        ctx.reset();
        ctx.save();
        ctx.scale(width / 18, height / 18);

        const unit = (x, y, w, h, r) => {
            ctx.beginPath();
            ctx.moveTo(x + r, y);
            ctx.arcTo(x + w, y, x + w, y + h, r);
            ctx.arcTo(x + w, y + h, x, y + h, r);
            ctx.arcTo(x, y + h, x, y, r);
            ctx.arcTo(x, y, x + w, y, r);
            ctx.closePath();
            ctx.fill();
        };
        const dot = (cx, cy, r) => {
            ctx.beginPath();
            ctx.arc(cx, cy, r, 0, 2 * Math.PI);
            ctx.fill();
        };

        ctx.fillStyle = root.color;
        for (const top of [1, 7, 13])
            unit(2, top, 14, 4, 1.5);

        ctx.globalCompositeOperation = "destination-out";
        for (const led of [3, 9, 15])
            dot(4.75, led, 1);
        if (root.problem) {
            dot(15, 3, 3.75);
            ctx.globalCompositeOperation = "source-over";
            ctx.fillStyle = root.badgeColor;
            dot(15, 3, 2.5);
        }
        ctx.restore();
    }
}
