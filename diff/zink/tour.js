const ws = workspace.stackingOrder.filter(w => w.normalWindow);
let t = 0;
function later(ms, f) { const tm = new QTimer(); tm.singleShot = true; tm.timeout.connect(f); tm.start(ms); }
ws.forEach((w, i) => {
    later(500 + i * 3000, () => { w.frameGeometry = { x: 100 + 80 * i, y: 80 + 60 * i, width: 700, height: 500 }; });
    later(1500 + i * 3000, () => { w.minimized = true; });
    later(2500 + i * 3000, () => { w.minimized = false; workspace.activeWindow = w; });
});
later(500 + ws.length * 3000, () => { ws.forEach(w => { w.opacity = 0.7; }); });
