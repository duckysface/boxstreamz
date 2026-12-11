package io.github.duckysface.boxstreamz;

import android.content.Context;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URI;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

/** Fichiers de BoxStreamz (même organisation que sur Windows) : apps.json, stats/, blocked/, sessions/, icons/. */
final class Data {
    private Data() {}

    static File root(Context c) { return c.getFilesDir(); }

    static File sub(Context c, String name) {
        File d = new File(root(c), name);
        if (!d.isDirectory()) d.mkdirs();
        return d;
    }

    static String readText(File f) {
        try (InputStream in = new FileInputStream(f)) {
            return new String(readAll(in, 64 * 1024 * 1024), StandardCharsets.UTF_8);
        } catch (IOException e) {
            return null;
        }
    }

    /** Écriture atomique (fichier temporaire puis renommage). */
    static synchronized void writeText(File f, String s) {
        File tmp = new File(f.getPath() + ".tmp");
        try (FileOutputStream out = new FileOutputStream(tmp)) {
            out.write(s.getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            return;
        }
        if (!tmp.renameTo(f)) {
            f.delete();
            tmp.renameTo(f);
        }
    }

    static byte[] readAll(InputStream in, int limit) throws IOException {
        ByteArrayOutputStream bo = new ByteArrayOutputStream();
        byte[] buf = new byte[16384];
        int n;
        while ((n = in.read(buf)) > 0) {
            bo.write(buf, 0, n);
            if (bo.size() > limit) throw new IOException("trop gros");
        }
        return bo.toByteArray();
    }

    static long now() { return System.currentTimeMillis() / 1000; }

    // ---------- apps ----------

    static JSONArray apps(Context c) {
        String s = readText(new File(root(c), "apps.json"));
        try {
            if (s != null) return new JSONObject(s).optJSONArray("apps");
        } catch (JSONException ignored) {}
        return new JSONArray();
    }

    static void saveApps(Context c, JSONArray apps) {
        try {
            writeText(new File(root(c), "apps.json"), new JSONObject().put("apps", apps).toString(1));
        } catch (JSONException ignored) {}
    }

    static JSONObject app(Context c, String id) {
        JSONArray a = apps(c);
        for (int i = 0; i < a.length(); i++) {
            JSONObject o = a.optJSONObject(i);
            if (o != null && id.equals(o.optString("id"))) return o;
        }
        return null;
    }

    // ---------- stats ----------

    static JSONObject stats(Context c, String id) {
        String s = readText(new File(sub(c, "stats"), id + ".json"));
        try {
            if (s != null) return new JSONObject(s);
        } catch (JSONException ignored) {}
        JSONObject o = new JSONObject();
        try {
            o.put("blocked_requests", 0).put("blocked_redirects", 0).put("blocked_popups", 0).put("opens", 0).put("last_used", 0);
        } catch (JSONException ignored) {}
        return o;
    }

    static void saveStats(Context c, String id, JSONObject o) {
        writeText(new File(sub(c, "stats"), id + ".json"), o.toString());
    }

    // ---------- liens bloqués ----------

    static File blockedFile(Context c, String id) { return new File(sub(c, "blocked"), id + ".json"); }

    static JSONArray blocked(Context c, String id) {
        String s = readText(blockedFile(c, id));
        try {
            if (s != null) return new JSONArray(s);
        } catch (JSONException ignored) {}
        return new JSONArray();
    }

    /** Ajoute des entrées {t,kind,url} : même lien et même type remplacés, 400 dernières gardées. */
    static synchronized void appendBlocked(Context c, String id, JSONArray add) {
        if (add.length() == 0) return;
        JSONArray old = blocked(c, id);
        JSONArray out = new JSONArray();
        java.util.HashSet<String> seen = new java.util.HashSet<>();
        for (int i = 0; i < add.length(); i++) seen.add(key(add.optJSONObject(i)));
        for (int i = 0; i < old.length(); i++) {
            JSONObject o = old.optJSONObject(i);
            if (o != null && !seen.contains(key(o))) out.put(o);
        }
        for (int i = 0; i < add.length(); i++) out.put(add.optJSONObject(i));
        int skip = Math.max(0, out.length() - 400);
        JSONArray kept = new JSONArray();
        for (int i = skip; i < out.length(); i++) kept.put(out.opt(i));
        writeText(blockedFile(c, id), kept.toString());
    }

    private static String key(JSONObject o) { return o == null ? "" : o.optString("kind") + "|" + o.optString("url"); }

    // ---------- dernière page ----------

    static String lastUrl(Context c, String id) {
        String s = readText(new File(sub(c, "sessions"), id + ".txt"));
        return s == null || s.trim().isEmpty() ? null : s.trim();
    }

    static void saveLastUrl(Context c, String id, String url) {
        writeText(new File(sub(c, "sessions"), id + ".txt"), url);
    }

    // ---------- icônes ----------

    static File icon(Context c, String id) { return new File(sub(c, "icons"), id + ".png"); }

    // ---------- suppression ----------

    static void removeFiles(Context c, String id) {
        new File(sub(c, "stats"), id + ".json").delete();
        blockedFile(c, id).delete();
        new File(sub(c, "sessions"), id + ".txt").delete();
        icon(c, id).delete();
        deleteTree(new File(c.getDataDir(), "app_webview_" + id));
        deleteTree(new File(c.getCacheDir().getParentFile(), "cache/WebView/" + id));
    }

    static void deleteTree(File f) {
        if (f == null || !f.exists()) return;
        File[] kids = f.listFiles();
        if (kids != null) for (File k : kids) deleteTree(k);
        f.delete();
    }

    // ---------- adresses ----------

    static String host(String url) {
        try {
            String h = new URI(url).getHost();
            return h == null ? null : h.toLowerCase(Locale.ROOT);
        } catch (Exception e) {
            return null;
        }
    }

    private static final java.util.Set<String> SLD = new java.util.HashSet<>(java.util.Arrays.asList(
            "co", "com", "net", "org", "gov", "edu", "ac", "or", "ne", "go", "gouv", "asso", "nom"));

    /** Domaine du site (exemple.co.uk, exemple.fr) : approximation du domaine enregistrable. */
    static String site(String host) {
        if (host == null) return "";
        host = host.toLowerCase(Locale.ROOT);
        if (host.startsWith("www.")) host = host.substring(4);
        String[] p = host.split("\\.");
        if (p.length <= 2) return host;
        if (host.matches("[0-9.]+")) return host;
        String tld = p[p.length - 1], second = p[p.length - 2];
        int keep = (tld.length() == 2 && SLD.contains(second)) ? 3 : 2;
        StringBuilder b = new StringBuilder();
        for (int i = p.length - keep; i < p.length; i++) {
            if (b.length() > 0) b.append('.');
            b.append(p[i]);
        }
        return b.toString();
    }

    static String normalizeUrl(String in) {
        if (in == null) return null;
        String s = in.trim();
        if (s.isEmpty() || s.matches(".*\\s.*")) return null;
        if (!s.startsWith("http://") && !s.startsWith("https://")) s = "https://" + s;
        String h = host(s);
        return h == null || !h.contains(".") && !h.equals("localhost") ? null : s;
    }
}
