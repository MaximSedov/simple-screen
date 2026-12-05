// Decode at most one frame at a time. Keep the previous frame visible until the next is ready.
const painting = new WeakSet();
async function paintPreview(canvas) {
    if (painting.has(canvas)) return;
    painting.add(canvas);
    try {
        let frame;
        do {
            frame = canvas.dataset.frame;
            const image = new Image();
            image.src = frame;
            await image.decode();
            if (!canvas.isConnected) break;
            if (canvas.width !== image.width) canvas.width = image.width;
            if (canvas.height !== image.height) canvas.height = image.height;
            canvas.getContext("2d", {alpha: false}).drawImage(image, 0, 0);
        } while (frame !== canvas.dataset.frame);
    } finally {
        painting.delete(canvas);
    }
}
new MutationObserver(records => {
    for (const record of records) {
        if (record.type === "attributes") paintPreview(record.target);
        for (const node of record.addedNodes) {
            if (node.nodeType !== Node.ELEMENT_NODE) continue;
            if (node.matches("canvas[data-frame]")) paintPreview(node);
            node.querySelectorAll("canvas[data-frame]").forEach(paintPreview);
        }
    }
}).observe(document.documentElement, {subtree: true, childList: true, attributes: true, attributeFilter: ["data-frame"]});
document.addEventListener("pointerdown", event => {
    if (event.button === 0 && event.target.matches(".canvas-slot, .region")) {
        event.target.setPointerCapture(event.pointerId);
    }
}, true);
