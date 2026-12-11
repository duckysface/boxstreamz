package io.github.duckysface.boxstreamz;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.ActivityManager;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.CookieManager;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Executors;

/**
 * Une app BoxStreamz : un seul onglet, son propre navigateur (processus et dossier de données à elle),
 * pubs, traqueurs, pop-ups, nouveaux onglets et redirections vers d'autres sites bloqués sans bannière.
 * Quitter l'app (bouton Accueil, retour sur la première page) la laisse en veille dans les apps récentes.
 */
public abstract class WebActivity extends Activity {
    static final String EXTRA_APP = "app_id";

    private WebView web;
    private FrameLayout root;
    private View fullscreenView;
    private WebChromeClient.CustomViewCallback fullscreenCb;
    private String appId;
    private JSONObject app;
    private final List<String> sites = new ArrayList<>();
    private final JSONArray pending = new JSONArray();
    private final Handler ui = new Handler(Looper.getMainLooper());
    private String lastUrl;

    /** Script lancé au début de chaque page : window.open neutralisé, liens « nouvel onglet » gardés dans l'onglet. */
    private static final String GUARD_JS = "(()=>{if(window.__bx)return;window.__bx=1;"
            + "const same=h=>{try{const u=new URL(h,location.href),k=x=>x.split('.').slice(-2).join('.');"
            + "return /^https?:$/.test(u.protocol)&&k(u.hostname)===k(location.hostname)}catch(_){return false}};"
            + "try{Object.defineProperty(window,'open',{value:function(u){try{BXGuard.popup(u?String(new URL(u,location.href)):'')}catch(_){}return null},writable:false,configurable:false})}catch(_){}"
            + "const c=e=>{const a=e.target&&e.target.closest&&e.target.closest('a[href]');if(!a)return;"
            + "const nt=a.target&&!/^_(self|top|parent)$/.test(a.target);if(!nt)return;e.preventDefault();e.stopImmediatePropagation();"
            + "if(!e.isTrusted){try{BXGuard.popup(a.href)}catch(_){}return}if(same(a.href))location.assign(a.href);else try{BXGuard.popup(a.href)}catch(_){}};"
            + "addEventListener('click',c,true);addEventListener('auxclick',c,true);"
            + "addEventListener('submit',e=>{const f=e.target;if(f&&f.target&&!/^_(self|top)$/.test(f.target))f.target='_self'},true);})();";

    private static final String PAUSE_JS = "document.querySelectorAll('video,audio').forEach(m=>{try{m.pause()}catch(e){}})";

    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        appId = getIntent().getStringExtra(EXTRA_APP);
        app = appId == null ? null : Data.app(this, appId);
        if (app == null) {
            finishAndRemoveTask();
            return;
        }
        // Un navigateur par app : dossier de données (cookies, stockage, cache) propre à l'app.
        try {
            WebView.setDataDirectorySuffix(appId);
        } catch (IllegalStateException ignored) {}

        String h = Data.host(app.optString("url"));
        sites.add(Data.site(h));
        JSONArray extra = app.optJSONArray("extra_domains");
        if (extra != null) for (int i = 0; i < extra.length(); i++) sites.add(Data.site(extra.optString(i)));

        String name = app.optString("name", "App");
        Bitmap ic = BitmapFactory.decodeFile(Data.icon(this, appId).getPath());
        setTaskDescription(new ActivityManager.TaskDescription(name, ic, Color.parseColor("#16172A")));
        setTitle(name);

        root = new FrameLayout(this);
        root.setBackgroundColor(Color.parseColor("#16172A"));
        web = new WebView(this);
        root.addView(web, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        setContentView(root);
        applyInsets(root);

        web.setVerticalScrollBarEnabled(false); // pas de barre de défilement visible
        web.setHorizontalScrollBarEnabled(false);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setDatabaseEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setSupportMultipleWindows(true); // les nouvelles fenêtres passent par onCreateWindow… qui les refuse
        s.setJavaScriptCanOpenWindowsAutomatically(false);
        s.setLoadWithOverviewMode(true);
        s.setUseWideViewPort(true);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setSafeBrowsingEnabled(true);
        if (Build.VERSION.SDK_INT >= 29) s.setForceDark(WebSettings.FORCE_DARK_OFF);
        CookieManager.getInstance().setAcceptCookie(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false);

        web.addJavascriptInterface(new Object() {
            @android.webkit.JavascriptInterface
            public void popup(String url) { record("popup", url == null || url.isEmpty() ? "about:blank" : url); }
        }, "BXGuard");

        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                String u = r.getUrl().toString();
                String scheme = r.getUrl().getScheme();
                if (!"http".equals(scheme) && !"https".equals(scheme)) {
                    // intent://, market://, applis tierces… : jamais ouverts
                    if (!"about".equals(scheme) && !"data".equals(scheme) && !"blob".equals(scheme)) record("redirect", u);
                    return true;
                }
                if (!r.isForMainFrame()) return false;
                if (allowed(u)) return false;
                record("redirect", u);
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                Uri u = r.getUrl();
                String scheme = u.getScheme();
                if (!"http".equals(scheme) && !"https".equals(scheme)) return null;
                String host = u.getHost();
                if (r.isForMainFrame()) return null; // les changements de page passent par shouldOverrideUrlLoading
                if (Filters.blocked(host, sites)) {
                    record("request", u.toString());
                    return empty(403);
                }
                return null;
            }

            @Override
            public void onPageStarted(WebView v, String url, Bitmap favicon) {
                v.evaluateJavascript(GUARD_JS, null);
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                v.evaluateJavascript(GUARD_JS, null);
                remember(url);
            }

            @Override
            public void doUpdateVisitedHistory(WebView v, String url, boolean reload) {
                remember(url); // navigation interne des sites (pushState)
            }
        });

        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onCreateWindow(WebView v, boolean dialog, boolean userGesture, Message msg) {
                WebView.HitTestResult hr = v.getHitTestResult();
                String extra = hr == null ? null : hr.getExtra();
                record("popup", extra == null ? "about:blank" : extra);
                return false; // aucune nouvelle fenêtre, about:blank compris
            }

            @Override
            public void onReceivedTitle(WebView v, String title) {
                setTitle(title == null || title.isEmpty() ? name : title);
            }

            @Override
            public void onShowCustomView(View view, CustomViewCallback cb) {
                if (fullscreenView != null) { cb.onCustomViewHidden(); return; }
                fullscreenView = view;
                fullscreenCb = cb;
                root.addView(view, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
                root.setPadding(0, 0, 0, 0);
                setBarsHidden(true);
            }

            @Override
            public void onHideCustomView() { exitFullscreen(); }
        });

        JSONObject st = Data.stats(this, appId);
        try {
            st.put("opens", st.optLong("opens") + 1).put("last_used", Data.now());
        } catch (JSONException ignored) {}
        Data.saveStats(this, appId, st);

        // Filtres chargés avant la première requête, puis reprise à la dernière page consultée.
        Executors.newSingleThreadExecutor().execute(() -> {
            Filters.load(this);
            String last = Data.lastUrl(this, appId);
            String start = last != null && allowed(last) ? last : app.optString("url");
            ui.post(() -> {
                lastUrl = start;
                web.loadUrl(start);
            });
        });
        ui.postDelayed(flusher, 10000);
    }

    private final Runnable flusher = new Runnable() {
        @Override
        public void run() {
            flush();
            ui.postDelayed(this, 10000);
        }
    };

    private static WebResourceResponse empty(int code) {
        return new WebResourceResponse("text/plain", "utf-8", code, "Blocked", null, new ByteArrayInputStream(new byte[0]));
    }

    private boolean allowed(String url) {
        if (url == null) return false;
        if (!url.startsWith("http://") && !url.startsWith("https://")) return !url.startsWith("javascript:") && !url.startsWith("file:");
        return sites.contains(Data.site(Data.host(url)));
    }

    private void remember(String url) {
        if (url == null || !url.startsWith("http") || !allowed(url) || url.equals(lastUrl)) return;
        lastUrl = url;
        String id = appId;
        Executors.newSingleThreadExecutor().execute(() -> Data.saveLastUrl(this, id, url));
    }

    /** Blocage silencieux : rien ne s'affiche, le lien est noté pour la page « Liens bloqués ». */
    private void record(String kind, String url) {
        synchronized (pending) {
            try {
                pending.put(new JSONObject().put("t", Data.now()).put("kind", kind).put("url", url));
            } catch (JSONException ignored) {}
        }
    }

    private void flush() {
        final JSONArray add;
        synchronized (pending) {
            if (pending.length() == 0) return;
            add = new JSONArray();
            for (int i = 0; i < pending.length(); i++) add.put(pending.opt(i));
            while (pending.length() > 0) pending.remove(0);
        }
        final String id = appId;
        Executors.newSingleThreadExecutor().execute(() -> {
            JSONObject st = Data.stats(this, id);
            for (int i = 0; i < add.length(); i++) {
                String k = add.optJSONObject(i).optString("kind");
                String f = "popup".equals(k) ? "blocked_popups" : "redirect".equals(k) ? "blocked_redirects" : "blocked_requests";
                try {
                    st.put(f, st.optLong(f) + 1);
                } catch (JSONException ignored) {}
            }
            Data.saveStats(this, id, st);
            Data.appendBlocked(this, id, add);
        });
    }

    private void applyInsets(View v) {
        v.setOnApplyWindowInsetsListener((view, ins) -> {
            if (fullscreenView != null) {
                view.setPadding(0, 0, 0, 0);
            } else if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets b = ins.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                view.setPadding(b.left, b.top, b.right, b.bottom);
            } else {
                view.setPadding(ins.getSystemWindowInsetLeft(), ins.getSystemWindowInsetTop(), ins.getSystemWindowInsetRight(), ins.getSystemWindowInsetBottom());
            }
            return ins;
        });
    }

    private void setBarsHidden(boolean on) {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c == null) return;
            if (on) {
                c.hide(WindowInsets.Type.systemBars());
                c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            } else {
                c.show(WindowInsets.Type.systemBars());
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(on
                    ? View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    : 0);
        }
        root.requestApplyInsets();
    }

    private void exitFullscreen() {
        if (fullscreenView == null) return;
        root.removeView(fullscreenView);
        fullscreenView = null;
        if (fullscreenCb != null) fullscreenCb.onCustomViewHidden();
        fullscreenCb = null;
        setBarsHidden(false);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent); // réveil : la page reste là où elle était
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        if (fullscreenView != null) { exitFullscreen(); return; }
        if (web != null && web.canGoBack()) { web.goBack(); return; }
        // Première page du site : Retour deux fois = fermer complètement (Accueil = mettre en veille).
        long now = System.currentTimeMillis();
        if (now - lastBack < 2000) {
            closeCompletely();
            return;
        }
        lastBack = now;
        android.widget.Toast.makeText(this, "Appuie encore pour fermer l'app", android.widget.Toast.LENGTH_SHORT).show();
    }

    private long lastBack;

    /** Fermeture complète : tâche retirée des apps récentes, processus (et donc navigateur) arrêté. */
    private void closeCompletely() {
        flush();
        CookieManager.getInstance().flush();
        finishAndRemoveTask(); // le processus s'arrête dans onDestroy, une fois la tâche retirée
    }

    /** Veille : son et vidéo en pause, scripts suspendus, session et page gardées. */
    @Override
    protected void onPause() {
        super.onPause();
        if (web == null) return;
        web.evaluateJavascript(PAUSE_JS, null);
        web.onPause();
        flush();
        CookieManager.getInstance().flush();
    }

    @Override
    protected void onStop() {
        super.onStop();
        if (web != null) web.pauseTimers();
    }

    @Override
    protected void onStart() {
        super.onStart();
        if (web != null) web.resumeTimers();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (web != null) web.onResume();
        if (appId != null) {
            String id = appId;
            Executors.newSingleThreadExecutor().execute(() -> {
                JSONObject st = Data.stats(this, id);
                try {
                    st.put("last_used", Data.now());
                } catch (JSONException ignored) {}
                Data.saveStats(this, id, st);
            });
        }
    }

    @Override
    protected void onDestroy() {
        ui.removeCallbacks(flusher);
        flush();
        if (web != null) {
            CookieManager.getInstance().flush();
            web.destroy();
            web = null;
        }
        super.onDestroy();
        // App glissée hors des apps récentes : elle est fermée complètement, comme sur iPhone.
        if (isFinishing() && !isChangingConfigurations()) {
            ui.postDelayed(() -> android.os.Process.killProcess(android.os.Process.myPid()), 300);
        }
    }
}
