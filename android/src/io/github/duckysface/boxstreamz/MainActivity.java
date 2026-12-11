package io.github.duckysface.boxstreamz;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.WindowInsets;
import android.webkit.JavascriptInterface;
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
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Le store BoxStreamz : la même page que sur Windows, servie depuis l'APK et reliée au code Java. */
public class MainActivity extends Activity {
    static final String ORIGIN = "https://boxstreamz.local";
    private WebView web;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService bg = Executors.newFixedThreadPool(3);
    private String sharedUrl;

    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.parseColor("#16172A"));
        web = new WebView(this);
        web.setBackgroundColor(Color.parseColor("#16172A"));
        root.addView(web);
        setContentView(root);
        root.setOnApplyWindowInsetsListener((v, ins) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets b = ins.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(b.left, b.top, b.right, b.bottom);
            } else {
                v.setPadding(ins.getSystemWindowInsetLeft(), ins.getSystemWindowInsetTop(), ins.getSystemWindowInsetRight(), ins.getSystemWindowInsetBottom());
            }
            return ins;
        });

        web.setVerticalScrollBarEnabled(false); // pas de barre de défilement visible
        web.setHorizontalScrollBarEnabled(false);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setSupportMultipleWindows(false);
        if (Build.VERSION.SDK_INT >= 29) s.setForceDark(WebSettings.FORCE_DARK_OFF);
        web.addJavascriptInterface(new Bridge(), "BXAndroid");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                return serve(r.getUrl().toString());
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                return !r.getUrl().toString().startsWith(ORIGIN); // le store ne quitte jamais sa page
            }
        });
        sharedUrl = sharedLink(getIntent());
        web.loadUrl(ORIGIN + "/store.html");

        // Premier lancement ou listes vieilles de plus de 4 jours : mise à jour en arrière-plan.
        bg.execute(() -> {
            long age = Data.now() - Filters.lastUpdate(this);
            if (age > 4 * 86400) {
                String msg = Filters.update(this);
                push(evt("filters", msg));
            }
        });
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        String link = sharedLink(intent);
        if (link != null) openAddForm(link);
    }

    @Override
    protected void onResume() {
        super.onResume();
        push(evt("refresh", null)); // états « ouverte » à jour au retour dans le store
    }

    private static String sharedLink(Intent i) {
        if (i == null || !Intent.ACTION_SEND.equals(i.getAction())) return null;
        String t = i.getStringExtra(Intent.EXTRA_TEXT);
        if (t == null) return null;
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("https?://\\S+").matcher(t);
        return m.find() ? m.group() : null;
    }

    private void openAddForm(String link) {
        String js = "(()=>{const go=()=>{const b=document.querySelector('[data-view=store]');if(!b){setTimeout(go,100);return}b.click();"
                + "const f=document.querySelector('form');if(f&&f.url){f.url.value=" + JSONObject.quote(link) + ";f.url.focus()}};go()})()";
        ui.post(() -> web.evaluateJavascript(js, null));
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        web.evaluateJavascript("(()=>{const h=document.querySelector('.view.on');if(h&&h.id!=='v-home'){document.querySelector('.tabbar [data-view=home]').click();return 1}return 0})()",
                r -> {
                    if (!"1".equals(r)) moveTaskToBack(true);
                });
    }

    // ---------- fichiers de la page ----------

    private WebResourceResponse serve(String url) {
        if (!url.startsWith(ORIGIN + "/")) return blank(404);
        String path = url.substring(ORIGIN.length());
        int q = path.indexOf('?');
        if (q >= 0) path = path.substring(0, q);
        try {
            if (path.equals("/") || path.equals("/store.html")) {
                return ok("text/html", new ByteArrayInputStream(storeHtml().getBytes(StandardCharsets.UTF_8)));
            }
            if (path.startsWith("/icon/")) {
                String id = java.net.URLDecoder.decode(path.substring(6), "UTF-8");
                File f = Data.icon(this, id);
                return f.exists() ? ok("image/png", new FileInputStream(f)) : blank(404);
            }
            if (path.equals("/logo.svg")) return ok("image/svg+xml", getAssets().open("logo.svg"));
            if (path.startsWith("/fonts/") && path.endsWith(".woff2") && !path.contains("..")) {
                return ok("font/woff2", getAssets().open(path.substring(1)));
            }
        } catch (IOException ignored) {}
        return blank(404);
    }

    private String storeHtml() throws IOException {
        String html;
        try (InputStream in = getAssets().open("store.html")) {
            html = new String(Data.readAll(in, 8 * 1024 * 1024), StandardCharsets.UTF_8);
        }
        String boot = "<script>window.__BX_HOST='android';window.ipc={postMessage:function(s){BXAndroid.postMessage(s)}};</script>"
                + "<style>body.android #openData{display:none}body.android .scroll{scrollbar-width:none}body.android .scroll::-webkit-scrollbar{display:none}</style>";
        html = html.replaceFirst("<head>", "<head>" + boot);
        // Vocabulaire Android
        html = html.replace("Créer aussi un raccourci sur le Bureau", "Ajouter aussi à l'écran d'accueil")
                .replace("avec sa propre fenêtre et son icône dans le menu Démarrer", "avec son propre navigateur et son icône sur l'écran d'accueil")
                .replace("Recréer les raccourcis", "Ajouter à l'écran d'accueil")
                .replace("Son raccourci, son icône,", "Son icône,")
                .replace("une fenêtre, un onglet, zéro pub", "un onglet, zéro pub");
        return html;
    }

    private static WebResourceResponse ok(String mime, InputStream in) {
        WebResourceResponse r = new WebResourceResponse(mime, "utf-8", in);
        r.setResponseHeaders(Collections.singletonMap("Cache-Control", "no-cache"));
        return r;
    }

    private static WebResourceResponse blank(int code) {
        return new WebResourceResponse("text/plain", "utf-8", code, "Not found", null, new ByteArrayInputStream(new byte[0]));
    }

    // ---------- échanges avec la page ----------

    private void push(JSONObject m) {
        if (m == null) return;
        String js = "window.__recv&&__recv(" + m + ")";
        ui.post(() -> {
            if (web != null) web.evaluateJavascript(js, null);
        });
    }

    private static JSONObject evt(String name, String message) {
        try {
            JSONObject o = new JSONObject().put("event", name);
            if (message != null) o.put("message", message);
            return o;
        } catch (JSONException e) {
            return null;
        }
    }

    final class Bridge {
        @JavascriptInterface
        public void postMessage(String raw) {
            bg.execute(() -> {
                JSONObject m;
                try {
                    m = new JSONObject(raw);
                } catch (JSONException e) {
                    return;
                }
                String cmd = m.optString("cmd");
                if (!m.has("id")) return; // « win » (fenêtre) : sans objet sur Android
                JSONObject reply = new JSONObject();
                try {
                    reply.put("id", m.optLong("id"));
                    try {
                        Object data = handle(cmd, m);
                        reply.put("ok", true).put("data", data == null ? JSONObject.NULL : data);
                    } catch (Exception e) {
                        reply.put("ok", false).put("error", e.getMessage() == null ? "Erreur" : e.getMessage());
                    }
                } catch (JSONException ignored) {}
                push(reply);
                if (sharedUrl != null && "state".equals(cmd)) {
                    String link = sharedUrl;
                    sharedUrl = null;
                    openAddForm(link);
                }
            });
        }
    }

    private Object handle(String cmd, JSONObject m) throws Exception {
        String id = m.optString("app_id");
        switch (cmd) {
            case "state":
                return state();
            case "add": {
                JSONArray apps = Data.apps(this);
                JSONObject app = cleanApp(m.optJSONObject("app"), apps, null);
                apps.put(app);
                Data.saveApps(this, apps);
                finishInstall(app, true);
                return new JSONObject().put("id", app.getString("id")).put("name", app.getString("name"));
            }
            case "update": {
                JSONObject in = m.optJSONObject("app");
                String oldId = in == null ? "" : in.optString("id");
                JSONArray apps = Data.apps(this);
                int idx = indexOf(apps, oldId);
                if (idx < 0) throw new Exception("App introuvable");
                JSONObject old = apps.getJSONObject(idx);
                JSONObject app = cleanApp(in, apps, oldId);
                apps.put(idx, app);
                Data.saveApps(this, apps);
                boolean urlChanged = !String.valueOf(Data.host(old.optString("url"))).equals(Data.host(app.optString("url")));
                if (urlChanged || app.optBoolean("desktop_shortcut") && !old.optBoolean("desktop_shortcut")) finishInstall(app, urlChanged);
                return null;
            }
            case "remove": {
                JSONArray apps = Data.apps(this);
                int idx = indexOf(apps, id);
                if (idx < 0) throw new Exception("App introuvable");
                Slots.forget(this, id);
                apps.remove(idx);
                Data.saveApps(this, apps);
                Data.removeFiles(this, id);
                ShortcutManager sm = getSystemService(ShortcutManager.class);
                if (sm != null) {
                    try {
                        sm.disableShortcuts(Collections.singletonList(id), "App désinstallée");
                    } catch (RuntimeException ignored) {}
                }
                return null;
            }
            case "launch":
                if (Data.app(this, id) == null) throw new Exception("App introuvable");
                ui.post(() -> Slots.launch(this, id));
                return null;
            case "quit":
                Slots.quit(this, id);
                return null;
            case "shortcut": {
                JSONObject app = Data.app(this, id);
                if (app == null) throw new Exception("App introuvable");
                pinShortcut(app);
                return null;
            }
            case "icon": {
                JSONObject app = Data.app(this, id);
                if (app == null) throw new Exception("App introuvable");
                if (!Icons.fetch(this, id, app.optString("url"))) throw new Exception("Icône introuvable pour " + app.optString("name"));
                return null;
            }
            case "blocked":
                return blocked(id);
            case "clear_blocked": {
                JSONArray apps = Data.apps(this);
                for (int i = 0; i < apps.length(); i++) {
                    String a = apps.getJSONObject(i).optString("id");
                    if (id.isEmpty() || id.equals(a)) Data.blockedFile(this, a).delete();
                }
                return null;
            }
            case "update_filters":
                bg.execute(() -> push(evt("filters", Filters.update(this))));
                return null;
            case "open_data":
                return null;
            default:
                throw new Exception("Commande inconnue : " + cmd);
        }
    }

    private JSONObject state() throws JSONException {
        JSONArray apps = Data.apps(this);
        JSONArray out = new JSONArray();
        for (int i = 0; i < apps.length(); i++) {
            JSONObject a = new JSONObject(apps.getJSONObject(i).toString());
            String id = a.optString("id");
            File ic = Data.icon(this, id);
            a.put("stats", Data.stats(this, id));
            a.put("has_icon", ic.exists());
            a.put("icon_v", ic.exists() ? ic.lastModified() / 1000 : 0);
            a.put("has_thumb", false).put("thumb_v", 0);
            a.put("running", Slots.running(this, id));
            out.put(a);
        }
        long last = Filters.lastUpdate(this);
        JSONObject f = new JSONObject()
                .put("last_update", last == 0 ? JSONObject.NULL : last)
                .put("lists", Filters.LISTS.length)
                .put("lists_ok", Filters.listsOk(this));
        return new JSONObject().put("apps", out).put("filters", f);
    }

    private JSONArray blocked(String only) throws JSONException {
        List<JSONObject> all = new ArrayList<>();
        JSONArray apps = Data.apps(this);
        for (int i = 0; i < apps.length(); i++) {
            String a = apps.getJSONObject(i).optString("id");
            if (!only.isEmpty() && !only.equals(a)) continue;
            JSONArray b = Data.blocked(this, a);
            for (int j = 0; j < b.length(); j++) {
                JSONObject e = b.getJSONObject(j);
                all.add(new JSONObject().put("app_id", a).put("t", e.optLong("t")).put("kind", e.optString("kind")).put("url", e.optString("url")));
            }
        }
        all.sort((x, y) -> Long.compare(y.optLong("t"), x.optLong("t")));
        JSONArray out = new JSONArray();
        for (int i = 0; i < Math.min(600, all.size()); i++) out.put(all.get(i));
        return out;
    }

    private static int indexOf(JSONArray apps, String id) {
        for (int i = 0; i < apps.length(); i++) {
            JSONObject o = apps.optJSONObject(i);
            if (o != null && id.equals(o.optString("id"))) return i;
        }
        return -1;
    }

    /** Même validation que sur Windows : lien, nom (par défaut tiré du domaine), domaines en plus. */
    private static JSONObject cleanApp(JSONObject v, JSONArray apps, String existingId) throws Exception {
        if (v == null) throw new Exception("Données manquantes");
        String url = Data.normalizeUrl(v.optString("url"));
        if (url == null) throw new Exception("Lien invalide : colle une adresse du type https://exemple.com");
        String name = v.optString("name").trim();
        if (name.isEmpty()) {
            String base = Data.site(Data.host(url)).split("\\.")[0];
            name = base.isEmpty() ? "App" : base.substring(0, 1).toUpperCase(Locale.ROOT) + base.substring(1);
        }
        if (name.length() > 60) name = name.substring(0, 60);
        JSONArray extra = new JSONArray();
        JSONArray in = v.optJSONArray("extra_domains");
        if (in != null) {
            for (int i = 0; i < in.length(); i++) {
                String d = in.optString(i).trim().replaceFirst("^https?://", "").replaceFirst("^\\*\\.", "").replaceAll("/+$", "").toLowerCase(Locale.ROOT);
                if (d.contains(".") && !d.matches(".*\\s.*")) extra.put(d);
            }
        }
        return new JSONObject()
                .put("id", existingId != null ? existingId : makeId(apps, name))
                .put("name", name)
                .put("url", url)
                .put("extra_domains", extra)
                .put("desktop_shortcut", v.optBoolean("desktop_shortcut"))
                .put("favorite", v.optBoolean("favorite"));
    }

    private static String makeId(JSONArray apps, String name) {
        String base = name.toLowerCase(Locale.ROOT).replaceAll("[^a-z0-9]", "-").replaceAll("-+", "-").replaceAll("^-|-$", "");
        if (base.isEmpty()) base = "app";
        String id = base;
        int n = 2;
        while (indexOf(apps, id) >= 0) id = base + "-" + n++;
        return id;
    }

    /** Icône puis raccourci sur l'écran d'accueil (si demandé), en arrière-plan. */
    private void finishInstall(JSONObject app, boolean refetchIcon) {
        bg.execute(() -> {
            String id = app.optString("id");
            if (refetchIcon || !Data.icon(this, id).exists()) {
                if (!Icons.fetch(this, id, app.optString("url"))) {
                    push(evt("toast", "Icône introuvable pour " + app.optString("name") + ", lettre utilisée à la place"));
                }
            }
            if (app.optBoolean("desktop_shortcut")) pinShortcut(app);
            push(evt("refresh", null));
        });
    }

    private void pinShortcut(JSONObject app) {
        ShortcutManager sm = getSystemService(ShortcutManager.class);
        if (sm == null || !sm.isRequestPinShortcutSupported()) {
            push(evt("toast", "Ton écran d'accueil n'accepte pas les raccourcis"));
            return;
        }
        String id = app.optString("id");
        Intent open = new Intent(this, LaunchActivity.class)
                .setAction(Intent.ACTION_VIEW)
                .putExtra(WebActivity.EXTRA_APP, id);
        ShortcutInfo info = new ShortcutInfo.Builder(this, id)
                .setShortLabel(app.optString("name"))
                .setLongLabel(app.optString("name"))
                .setIcon(Icon.createWithAdaptiveBitmap(adaptiveIcon(this, app)))
                .setIntent(open)
                .build();
        ui.post(() -> {
            try {
                sm.requestPinShortcut(info, null);
            } catch (RuntimeException e) {
                push(evt("toast", "Raccourci non créé : " + e.getMessage()));
            }
        });
    }

    /** Icône adaptative 432 px : icône du site sur fond clair, sinon la lettre sur fond coloré. */
    static Bitmap adaptiveIcon(Context c, JSONObject app) {
        int size = 432;
        Bitmap out = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        Canvas cv = new Canvas(out);
        Bitmap ic = BitmapFactory.decodeFile(Data.icon(c, app.optString("id")).getPath());
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        if (ic != null) {
            cv.drawColor(Color.parseColor("#F4F5FA"));
            int inner = (int) (size * 0.46);
            int o = (size - inner) / 2;
            cv.drawBitmap(ic, null, new RectF(o, o, o + inner, o + inner), p);
        } else {
            String[] colors = {"#5B3DF5", "#16A37F", "#8A2BE2", "#1F8BB8", "#D9480F", "#C2255C"};
            String name = app.optString("name", "?");
            cv.drawColor(Color.parseColor(colors[Math.abs(name.hashCode()) % colors.length]));
            p.setColor(Color.WHITE);
            p.setTextSize(size * 0.3f);
            p.setTypeface(Typeface.create(Typeface.DEFAULT, Typeface.BOLD));
            p.setTextAlign(Paint.Align.CENTER);
            String letter = name.isEmpty() ? "?" : name.substring(0, 1).toUpperCase(Locale.ROOT);
            Paint.FontMetrics fm = p.getFontMetrics();
            cv.drawText(letter, size / 2f, size / 2f - (fm.ascent + fm.descent) / 2, p);
        }
        return out;
    }

    @Override
    protected void onDestroy() {
        if (web != null) {
            web.destroy();
            web = null;
        }
        bg.shutdown();
        super.onDestroy();
    }
}
