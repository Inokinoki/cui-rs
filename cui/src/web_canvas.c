/* Emscripten HTML5 <canvas> bridge for cui-rs (compiled only on target_os = "emscripten").
 *
 * Keeps zero external JS/npm dependencies and requires no extra emcc linker flags:
 * EM_JS functions compile straight into Emscripten's generated JS glue, using
 * HEAPU8 + TextEncoder/TextDecoder + $getWasmTableEntry for version-stable interop.
 */

#include <stddef.h>
#include <stdint.h>
#include <emscripten/em_js.h>
#include <emscripten/em_macros.h>

EM_JS_DEPS(cui_web_canvas_deps, "$getWasmTableEntry");

typedef struct cui_web_callbacks {
    void *user;
    uint8_t *(*alloc_scratch)(void *user, size_t len);
    void (*on_frame)(void *user, double now_ms);
    void (*on_resize)(void *user, float css_w, float css_h, float dpr);
    void (*on_pointer_move)(void *user, float x, float y);
    void (*on_pointer_button)(void *user, int button, int down, float x, float y);
    void (*on_pointer_leave)(void *user);
    void (*on_wheel)(void *user, float dx, float dy, float x, float y);
    void (*on_key)(void *user, int key, int down, int mods);
    void (*on_text)(void *user, const uint8_t *utf8, size_t len);
    void (*on_paste)(void *user, const uint8_t *utf8, size_t len, int mods);
    void (*on_focus)(void *user, int focused);
    void (*on_theme)(void *user, int dark);
} cui_web_callbacks;

/* Shared per-module JS state and helpers initialized lazily on first call. */
EM_JS(void, cui_web_init_js, (void), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    if (root.__cuiWeb) return;

    var dec = new TextDecoder("utf-8");
    var enc = new TextEncoder();

    function readCStr(ptr) {
        if (!ptr) return "";
        var end = ptr;
        while (HEAPU8[end] !== 0) end++;
        return dec.decode(HEAPU8.subarray(ptr, end));
    }

    function readBytes(ptr, len) {
        if (!ptr || len <= 0) return "";
        return dec.decode(HEAPU8.subarray(ptr, ptr + len));
    }

    var isMac = typeof navigator !== "undefined" &&
        /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent || "");

    function mapMods(e) {
        var m = 0;
        if (e.shiftKey) m |= 1;
        if (e.ctrlKey) m |= 2;
        if (e.altKey) m |= 4;
        if (e.metaKey) {
            m |= 8;
            if (isMac) m |= 2;
        }
        return m;
    }

    function mapKey(e) {
        var k = e.key || "";
        var c = e.code || "";
        switch (k) {
            case "Tab": return 1;
            case "Enter": return 2;
            case "Escape": return 3;
            case "Backspace": return 4;
            case "Delete": return 5;
            case " ": return 6;
            case "ArrowLeft": return 7;
            case "ArrowRight": return 8;
            case "ArrowUp": return 9;
            case "ArrowDown": return 10;
            case "Home": return 11;
            case "End": return 12;
            case "PageUp": return 13;
            case "PageDown": return 14;
            case "-": return 51;
            case "=": return 52;
            case ",": return 53;
            case ".": return 54;
            case "/": return 55;
        }
        if (k.length === 1) {
            var ch = k.charCodeAt(0);
            if (ch >= 65 && ch <= 90) return 15 + (ch - 65);
            if (ch >= 97 && ch <= 122) return 15 + (ch - 97);
            if (ch >= 48 && ch <= 57) return 41 + (ch - 48);
        }
        if (k.length >= 2 && k.length <= 3 && k.charCodeAt(0) === 70) {
            var fn = parseInt(k.slice(1), 10);
            if (fn >= 1 && fn <= 12 && k === "F" + fn) return 55 + fn;
        }
        if (c === "Space") return 6;
        if (c === "NumpadEnter") return 2;
        if (c.length === 4 && c.slice(0, 3) === "Key") {
            var kc = c.charCodeAt(3);
            if (kc >= 65 && kc <= 90) return 15 + (kc - 65);
        }
        if (c.length === 6 && c.slice(0, 5) === "Digit") {
            var dc = c.charCodeAt(5);
            if (dc >= 48 && dc <= 57) return 41 + (dc - 48);
        }
        if (c.length === 7 && c.slice(0, 6) === "Numpad") {
            var nc = c.charCodeAt(6);
            if (nc >= 48 && nc <= 57) return 41 + (nc - 48);
        }
        switch (c) {
            case "Minus": case "NumpadSubtract": return 51;
            case "Equal": return 52;
            case "Comma": return 53;
            case "Period": case "NumpadDecimal": return 54;
            case "Slash": case "NumpadDivide": return 55;
        }
        return 0;
    }

    function isPrintable(k) {
        if (!k) return 0;
        var chars = Array.from(k);
        if (chars.length !== 1) return 0;
        var cp = k.codePointAt(0);
        return cp >= 0x20 && cp !== 0x7f ? 1 : 0;
    }

    function syncBackingSize(s, targetW, targetH, cssW, cssH) {
        var canvas = s.canvas;
        if (canvas.width === targetW && canvas.height === targetH) return 0;
        canvas.width = targetW;
        canvas.height = targetH;
        s.img = null;
        if (cssW > 0 && cssH > 0) {
            var after = canvas.getBoundingClientRect();
            if (Math.abs(after.width - targetW) < 1 && Math.abs(targetW - cssW) > 1) {
                if (!s.pinnedStyle) {
                    s.origStyleW = canvas.style.width;
                    s.origStyleH = canvas.style.height;
                    s.pinnedStyle = 1;
                }
                canvas.style.width = cssW + "px";
                canvas.style.height = cssH + "px";
            }
        }
        return 1;
    }

    function measure(s) {
        var rect = s.canvas.getBoundingClientRect();
        var dpr = typeof window !== "undefined" ? (window.devicePixelRatio || 1) : 1;
        if (!(dpr > 0) || !isFinite(dpr)) dpr = 1;
        if (dpr > 8) dpr = 8;
        return { w: rect.width, h: rect.height, dpr: dpr };
    }

    function sendUtf8(s, fn, str, extraArg, hasExtra) {
        var bytes = enc.encode(str);
        var ptr = 0;
        if (bytes.length > 0) {
            ptr = s.alloc(s.user, bytes.length);
            if (!ptr) return;
            HEAPU8.set(bytes, ptr);
        }
        if (hasExtra) {
            fn(s.user, ptr, bytes.length, extraArg);
        } else {
            fn(s.user, ptr, bytes.length);
        }
    }

    root.__cuiWeb = {
        nextId: 1,
        map: new Map(),
        dec: dec,
        enc: enc,
        isMac: isMac,
        readCStr: readCStr,
        readBytes: readBytes,
        mapMods: mapMods,
        mapKey: mapKey,
        isPrintable: isPrintable,
        syncBackingSize: syncBackingSize,
        measure: measure,
        sendUtf8: sendUtf8,
        emojiCanvas: null,
        emojiCtx: null
    };
});

EM_JS(int, cui_web_mount_js, (
    const char *selector,
    uintptr_t user,
    uintptr_t fn_alloc,
    uintptr_t fn_frame,
    uintptr_t fn_resize,
    uintptr_t fn_pmove,
    uintptr_t fn_pbutton,
    uintptr_t fn_pleave,
    uintptr_t fn_wheel,
    uintptr_t fn_key,
    uintptr_t fn_text,
    uintptr_t fn_paste,
    uintptr_t fn_focus,
    uintptr_t fn_theme,
    float *out_w,
    float *out_h,
    float *out_dpr
), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || typeof document === "undefined") return 0;

    var sel = W.readCStr(selector);
    var canvas = null;
    if (sel) {
        try { canvas = document.querySelector(sel); } catch (_) { canvas = null; }
    } else {
        canvas = document.querySelector("#canvas") || document.querySelector("canvas");
    }
    if (!canvas || typeof canvas.getContext !== "function") return 0;

    var ctx = canvas.getContext("2d", { alpha: false }) || canvas.getContext("2d");
    if (!ctx) return 0;

    var id = W.nextId++;
    var s = {
        id: id,
        canvas: canvas,
        ctx: ctx,
        user: user,
        alloc: getWasmTableEntry(fn_alloc),
        onFrame: getWasmTableEntry(fn_frame),
        onResize: getWasmTableEntry(fn_resize),
        onMove: getWasmTableEntry(fn_pmove),
        onButton: getWasmTableEntry(fn_pbutton),
        onLeave: getWasmTableEntry(fn_pleave),
        onWheel: getWasmTableEntry(fn_wheel),
        onKey: getWasmTableEntry(fn_key),
        onText: getWasmTableEntry(fn_text),
        onPaste: getWasmTableEntry(fn_paste),
        onFocus: getWasmTableEntry(fn_focus),
        onTheme: getWasmTableEntry(fn_theme),
        rafId: 0,
        rafFallbackId: 0,
        timerId: 0,
        img: null,
        imgBuf: null,
        imgPtr: 0,
        imgW: 0,
        imgH: 0,
        lastCursor: -1,
        cssW: 0,
        cssH: 0,
        dpr: 1,
        pendingPasteMods: 2,
        pinnedStyle: 0,
        origStyleW: "",
        origStyleH: "",
        origTabIndex: canvas.getAttribute("tabindex"),
        origTouchAction: canvas.style.touchAction,
        origOutline: canvas.style.outline,
        origCursor: canvas.style.cursor,
        cleanups: []
    };

    if (s.origTabIndex === null) canvas.tabIndex = 0;
    canvas.style.touchAction = "none";
    if (!canvas.style.outline) canvas.style.outline = "none";

    var m = W.measure(s);
    var cssW = m.w > 0 ? m.w : (canvas.width || 640);
    var cssH = m.h > 0 ? m.h : (canvas.height || 400);
    var dpr = m.dpr;
    if (cssW * dpr > 16384) cssW = Math.floor(16384 / dpr);
    if (cssH * dpr > 16384) cssH = Math.floor(16384 / dpr);
    s.cssW = cssW;
    s.cssH = cssH;
    s.dpr = dpr;

    var pw = Math.max(1, Math.round(cssW * dpr));
    var ph = Math.max(1, Math.round(cssH * dpr));
    W.syncBackingSize(s, pw, ph, cssW, cssH);

    var dv = new DataView(HEAPU8.buffer);
    dv.setFloat32(out_w, cssW, true);
    dv.setFloat32(out_h, cssH, true);
    dv.setFloat32(out_dpr, dpr, true);

    function listen(target, type, fn, opts) {
        target.addEventListener(type, fn, opts);
        s.cleanups.push(function() { target.removeEventListener(type, fn, opts); });
    }

    function coords(e) {
        var r = canvas.getBoundingClientRect();
        return { x: e.clientX - r.left, y: e.clientY - r.top };
    }

    function checkResize() {
        var cur = W.measure(s);
        var nw = cur.w;
        var nh = cur.h;
        var nd = cur.dpr;
        if (nw > 0 && nh > 0) {
            if (nw * nd > 16384) nw = Math.floor(16384 / nd);
            if (nh * nd > 16384) nh = Math.floor(16384 / nd);
            if (Math.abs(nw - s.cssW) > 0.25 || Math.abs(nh - s.cssH) > 0.25 || Math.abs(nd - s.dpr) > 0.001) {
                s.cssW = nw;
                s.cssH = nh;
                s.dpr = nd;
                W.syncBackingSize(s, Math.max(1, Math.round(nw * nd)), Math.max(1, Math.round(nh * nd)), nw, nh);
                s.onResize(s.user, nw, nh, nd);
            }
        }
    }

    if (typeof ResizeObserver !== "undefined") {
        var ro = new ResizeObserver(checkResize);
        ro.observe(canvas);
        s.cleanups.push(function() { ro.disconnect(); });
    }
    if (typeof window !== "undefined") {
        listen(window, "resize", checkResize, false);
    }

    listen(canvas, "pointerdown", function(e) {
        var btn = e.button === 0 ? 0 : (e.button === 2 ? 1 : (e.button === 1 ? 2 : -1));
        if (btn < 0) return;
        var p = coords(e);
        if (document.activeElement !== canvas) {
            try { canvas.focus({ preventScroll: true }); } catch (_) { canvas.focus(); }
        }
        try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
        e.preventDefault();
        s.onButton(s.user, btn, 1, p.x, p.y);
    }, false);

    listen(canvas, "pointermove", function(e) {
        var p = coords(e);
        s.onMove(s.user, p.x, p.y);
    }, false);

    function onPointerEnd(e) {
        var btn = e.button === 0 ? 0 : (e.button === 2 ? 1 : (e.button === 1 ? 2 : 0));
        var p = coords(e);
        try {
            if (canvas.hasPointerCapture && canvas.hasPointerCapture(e.pointerId)) {
                canvas.releasePointerCapture(e.pointerId);
            }
        } catch (_) {}
        s.onButton(s.user, btn, 0, p.x, p.y);
    }
    listen(canvas, "pointerup", onPointerEnd, false);
    listen(canvas, "pointercancel", onPointerEnd, false);

    listen(canvas, "pointerleave", function(e) {
        if (e.buttons === 0) s.onLeave(s.user);
    }, false);

    listen(canvas, "contextmenu", function(e) {
        e.preventDefault();
    }, false);

    listen(canvas, "wheel", function(e) {
        var p = coords(e);
        var scale = e.deltaMode === 1 ? 1.0 : (e.deltaMode === 2 ? 10.0 : (1.0 / 44.0));
        var dx = -e.deltaX * scale;
        var dy = -e.deltaY * scale;
        e.preventDefault();
        s.onWheel(s.user, dx, dy, p.x, p.y);
    }, { passive: false });

    listen(canvas, "keydown", function(e) {
        var mods = W.mapMods(e);
        var key = W.mapKey(e);
        var primary = W.isMac ? e.metaKey : e.ctrlKey;
        if (primary && !e.altKey && (e.code === "KeyV" || (e.key && e.key.toLowerCase() === "v"))) {
            s.pendingPasteMods = mods;
            return;
        }
        var shouldPrevent =
            key === 1 || key === 4 || key === 6 ||
            (key >= 7 && key <= 14) ||
            (primary && !e.altKey && (
                key === 15 || key === 20 || key === 25 || key === 33 ||
                key === 38 || key === 39 || key === 40
            ));
        if (shouldPrevent) e.preventDefault();
        if (e.isComposing || e.keyCode === 229) return;
        s.onKey(s.user, key, 1, mods);
        if (!e.ctrlKey && !e.metaKey && W.isPrintable(e.key)) {
            W.sendUtf8(s, s.onText, e.key, 0, 0);
        }
    }, false);

    listen(canvas, "keyup", function(e) {
        var mods = W.mapMods(e);
        var key = W.mapKey(e);
        s.onKey(s.user, key, 0, mods);
    }, false);

    listen(canvas, "compositionend", function(e) {
        if (e.data) W.sendUtf8(s, s.onText, e.data, 0, 0);
    }, false);

    if (typeof window !== "undefined") {
        listen(window, "paste", function(e) {
            if (document.activeElement !== canvas) return;
            var text = e.clipboardData ? (e.clipboardData.getData("text/plain") || "") : "";
            e.preventDefault();
            W.sendUtf8(s, s.onPaste, text, s.pendingPasteMods || 2, 1);
        }, false);
    }

    listen(canvas, "focus", function() { s.onFocus(s.user, 1); }, false);
    listen(canvas, "blur", function() { s.onFocus(s.user, 0); }, false);

    if (typeof window !== "undefined" && window.matchMedia) {
        var mq = window.matchMedia("(prefers-color-scheme: dark)");
        var onTheme = function(ev) { s.onTheme(s.user, ev.matches ? 1 : 0); };
        if (mq.addEventListener) {
            mq.addEventListener("change", onTheme);
            s.cleanups.push(function() { mq.removeEventListener("change", onTheme); });
        } else if (mq.addListener) {
            mq.addListener(onTheme);
            s.cleanups.push(function() { mq.removeListener(onTheme); });
        }
    }

    W.map.set(id, s);
    return id;
});

int cui_web_mount(
    const char *selector,
    const cui_web_callbacks *cb,
    float *out_w,
    float *out_h,
    float *out_dpr
) {
    if (!cb || !out_w || !out_h || !out_dpr) return 0;
    cui_web_init_js();
    return cui_web_mount_js(
        selector,
        (uintptr_t)cb->user,
        (uintptr_t)cb->alloc_scratch,
        (uintptr_t)cb->on_frame,
        (uintptr_t)cb->on_resize,
        (uintptr_t)cb->on_pointer_move,
        (uintptr_t)cb->on_pointer_button,
        (uintptr_t)cb->on_pointer_leave,
        (uintptr_t)cb->on_wheel,
        (uintptr_t)cb->on_key,
        (uintptr_t)cb->on_text,
        (uintptr_t)cb->on_paste,
        (uintptr_t)cb->on_focus,
        (uintptr_t)cb->on_theme,
        out_w,
        out_h,
        out_dpr
    );
}

EM_JS(void, cui_web_unmount, (int handle), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W) return;
    var s = W.map.get(handle);
    if (!s) return;
    W.map.delete(handle);
    if (s.rafId) {
        cancelAnimationFrame(s.rafId);
        s.rafId = 0;
    }
    if (s.rafFallbackId) {
        clearTimeout(s.rafFallbackId);
        s.rafFallbackId = 0;
    }
    if (s.timerId) {
        clearTimeout(s.timerId);
        s.timerId = 0;
    }
    for (var i = 0; i < s.cleanups.length; i++) {
        try { s.cleanups[i](); } catch (_) {}
    }
    s.cleanups.length = 0;
    if (s.origTabIndex === null) s.canvas.removeAttribute("tabindex");
    else s.canvas.setAttribute("tabindex", s.origTabIndex);
    s.canvas.style.touchAction = s.origTouchAction;
    s.canvas.style.outline = s.origOutline;
    s.canvas.style.cursor = s.origCursor;
    if (s.pinnedStyle) {
        s.canvas.style.width = s.origStyleW;
        s.canvas.style.height = s.origStyleH;
    }
});

EM_JS(void, cui_web_schedule_frame, (int handle), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W) return;
    var s = W.map.get(handle);
    if (!s) return;
    if (s.timerId) {
        clearTimeout(s.timerId);
        s.timerId = 0;
    }
    if (s.rafId || s.rafFallbackId) return;
    function fire(ts) {
        if (s.rafId) {
            cancelAnimationFrame(s.rafId);
            s.rafId = 0;
        }
        if (s.rafFallbackId) {
            clearTimeout(s.rafFallbackId);
            s.rafFallbackId = 0;
        }
        if (W.map.get(handle) !== s) return;
        s.onFrame(s.user, ts);
    }
    s.rafId = requestAnimationFrame(fire);
    if (typeof document === "undefined" || !document.hidden) {
        s.rafFallbackId = setTimeout(function() {
            var now = (typeof performance !== "undefined" && performance.now) ? performance.now() : Date.now();
            fire(now);
        }, 50);
    }
});

EM_JS(void, cui_web_schedule_wakeup, (int handle, double delay_ms), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W) return;
    var s = W.map.get(handle);
    if (!s || s.rafId || s.rafFallbackId) return;
    if (s.timerId) {
        clearTimeout(s.timerId);
        s.timerId = 0;
    }
    var ms = delay_ms > 0 ? delay_ms : 0;
    s.timerId = setTimeout(function() {
        s.timerId = 0;
        if (W.map.get(handle) !== s || s.rafId || s.rafFallbackId) return;
        function fire(ts) {
            if (s.rafId) {
                cancelAnimationFrame(s.rafId);
                s.rafId = 0;
            }
            if (s.rafFallbackId) {
                clearTimeout(s.rafFallbackId);
                s.rafFallbackId = 0;
            }
            if (W.map.get(handle) !== s) return;
            s.onFrame(s.user, ts);
        }
        s.rafId = requestAnimationFrame(fire);
        if (typeof document === "undefined" || !document.hidden) {
            s.rafFallbackId = setTimeout(function() {
                var now = (typeof performance !== "undefined" && performance.now) ? performance.now() : Date.now();
                fire(now);
            }, 50);
        }
    }, ms);
});

EM_JS(void, cui_web_get_metrics, (int handle, float *out_w, float *out_h, float *out_dpr), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W) return;
    var s = W.map.get(handle);
    if (!s) return;
    var cur = W.measure(s);
    var nw = cur.w;
    var nh = cur.h;
    var nd = cur.dpr;
    if (nw > 0 && nh > 0) {
        if (nw * nd > 16384) nw = Math.floor(16384 / nd);
        if (nh * nd > 16384) nh = Math.floor(16384 / nd);
        s.cssW = nw;
        s.cssH = nh;
        s.dpr = nd;
    }
    var dv = new DataView(HEAPU8.buffer);
    dv.setFloat32(out_w, nw, true);
    dv.setFloat32(out_h, nh, true);
    dv.setFloat32(out_dpr, nd, true);
});

EM_JS(void, cui_web_present, (int handle, const uint8_t *rgba, int w, int h, int dx, int dy, int dw, int dh), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || w <= 0 || h <= 0 || !rgba) return;
    var s = W.map.get(handle);
    if (!s) return;
    var resized = W.syncBackingSize(s, w, h, s.cssW, s.cssH);
    var len = w * h * 4;
    var shared = typeof SharedArrayBuffer !== "undefined" && HEAPU8.buffer instanceof SharedArrayBuffer;
    if (shared) {
        if (!s.img || s.imgW !== w || s.imgH !== h) {
            s.img = s.ctx.createImageData(w, h);
            s.imgW = w;
            s.imgH = h;
        }
        s.img.data.set(HEAPU8.subarray(rgba, rgba + len));
    } else if (!s.img || s.imgW !== w || s.imgH !== h || s.imgBuf !== HEAPU8.buffer || s.imgPtr !== rgba) {
        s.imgBuf = HEAPU8.buffer;
        s.imgPtr = rgba;
        s.imgW = w;
        s.imgH = h;
        s.img = new ImageData(new Uint8ClampedArray(HEAPU8.buffer, rgba, len), w, h);
    }
    if (!resized && dw > 0 && dh > 0 && (dx !== 0 || dy !== 0 || dw !== w || dh !== h)) {
        s.ctx.putImageData(s.img, 0, 0, dx, dy, dw, dh);
    } else {
        s.ctx.putImageData(s.img, 0, 0);
    }
});

EM_JS(void, cui_web_set_cursor, (int handle, int cursor), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W) return;
    var s = W.map.get(handle);
    if (!s || s.lastCursor === cursor) return;
    s.lastCursor = cursor;
    var names = ["default", "pointer", "text", "ew-resize", "ns-resize", "move", "not-allowed"];
    s.canvas.style.cursor = names[cursor] || "default";
});

EM_JS(void, cui_web_set_clipboard_js, (const char *utf8), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || !utf8) return;
    var text = W.readCStr(utf8);
    if (typeof navigator !== "undefined" && navigator.clipboard && navigator.clipboard.writeText) {
        try { navigator.clipboard.writeText(text).catch(function() {}); } catch (_) {}
    }
});

void cui_web_set_clipboard(const char *utf8) {
    cui_web_init_js();
    cui_web_set_clipboard_js(utf8);
}

EM_JS(void, cui_web_set_title_js, (const char *utf8), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || typeof document === "undefined") return;
    document.title = W.readCStr(utf8);
});

void cui_web_set_title(const char *utf8) {
    cui_web_init_js();
    cui_web_set_title_js(utf8);
}

EM_JS(int, cui_web_system_dark, (void), {
    if (typeof window !== "undefined" && window.matchMedia) {
        return window.matchMedia("(prefers-color-scheme: dark)").matches ? 1 : 0;
    }
    return 0;
});

EM_JS(int, cui_web_open_url_js, (const char *utf8), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || typeof window === "undefined" || !utf8) return 0;
    var url = W.readCStr(utf8);
    if (!url) return 0;
    var win = window.open(url, "_blank", "noopener,noreferrer");
    return win ? 1 : 0;
});

int cui_web_open_url(const char *utf8) {
    cui_web_init_js();
    return cui_web_open_url_js(utf8);
}

EM_JS(int, cui_web_draw_emoji, (const char *utf8, int len, int px, uint8_t *rgba), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || typeof document === "undefined" || !utf8 || len <= 0 || px <= 0 || !rgba) return 0;
    var text = W.readBytes(utf8, len);
    if (!text) return 0;
    if (!W.emojiCanvas) {
        W.emojiCanvas = document.createElement("canvas");
        W.emojiCtx = W.emojiCanvas.getContext("2d", { willReadFrequently: true });
    }
    var c = W.emojiCanvas;
    var ctx = W.emojiCtx;
    if (!ctx) return 0;
    if (c.width !== px || c.height !== px) {
        c.width = px;
        c.height = px;
    } else {
        ctx.clearRect(0, 0, px, px);
    }
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = Math.round(px * 0.82) + "px Apple Color Emoji, Segoe UI Emoji, Noto Color Emoji, sans-serif";
    ctx.fillText(text, px * 0.5, px * 0.54);
    var data = ctx.getImageData(0, 0, px, px).data;
    var hasInk = 0;
    for (var i = 3; i < data.length; i += 4) {
        if (data[i] !== 0) { hasInk = 1; break; }
    }
    if (!hasInk) return 0;
    HEAPU8.set(data, rgba);
    return 1;
});

EM_JS(double, cui_web_now_ms, (void), {
    if (typeof performance !== "undefined" && performance.now) return performance.now();
    return Date.now();
});

EM_JS(int, cui_web_is_focused, (int handle), {
    var root = typeof Module !== "undefined" ? Module : globalThis;
    var W = root.__cuiWeb;
    if (!W || typeof document === "undefined") return 0;
    var s = W.map.get(handle);
    return s && document.activeElement === s.canvas ? 1 : 0;
});
