package io.github.duckysface.boxstreamz;

import android.content.Context;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * Blocage réseau sur Android : mêmes listes que la version Windows (EasyList, uBlock, Brave, AdGuard…).
 * La vue web d'Android ne permet pas le moteur complet de Brave : on garde les règles de domaine
 * (« ||domaine^ » et listes hosts), qui couvrent l'essentiel des pubs, traqueurs et pop-ups.
 */
final class Filters {
    private Filters() {}

    static final String[][] LISTS = {
            {"easylist", "https://easylist.to/easylist/easylist.txt"},
            {"easyprivacy", "https://easylist.to/easylist/easyprivacy.txt"},
            {"ublock-filters", "https://ublockorigin.github.io/uAssets/filters/filters.txt"},
            {"ublock-privacy", "https://ublockorigin.github.io/uAssets/filters/privacy.txt"},
            {"ublock-badware", "https://ublockorigin.github.io/uAssets/filters/badware.txt"},
            {"ublock-unbreak", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt"},
            {"ublock-quick-fixes", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt"},
            {"ublock-resource-abuse", "https://ublockorigin.github.io/uAssets/filters/resource-abuse.txt"},
            {"brave-specific", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt"},
            {"brave-firstparty", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty.txt"},
            {"brave-unbreak", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt"},
            {"adguard-base", "https://filters.adtidy.org/extension/ublock/filters/2.txt"},
            {"adguard-tracking", "https://filters.adtidy.org/extension/ublock/filters/3.txt"},
            {"adguard-popups", "https://filters.adtidy.org/extension/ublock/filters/19.txt"},
            {"adguard-french", "https://filters.adtidy.org/extension/ublock/filters/16.txt"},
            {"liste-fr", "https://easylist-downloads.adblockplus.org/liste_fr.txt"},
            {"urlhaus", "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-ag.txt"},
            {"fanboy-cookies", "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt"},
            {"peter-lowe", "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&showintro=0&mimetype=plaintext"},
    };

    /** Options sans effet sur un blocage par domaine (la règle bloque alors tout le domaine). */
    private static final Set<String> OK_OPTS = new HashSet<>(Arrays.asList(
            "third-party", "3p", "script", "image", "stylesheet", "subdocument", "frame", "xmlhttprequest", "xhr",
            "popup", "all", "important", "ping", "media", "object", "other", "websocket", "font", "beacon", "doc", "document"));

    private static volatile Set<String> block = new HashSet<>();
    private static volatile Set<String> allow = new HashSet<>();

    static File dir(Context c) { return Data.sub(c, "filters"); }

    static long lastUpdate(Context c) {
        File f = new File(dir(c), "domains.txt");
        return f.exists() ? f.lastModified() / 1000 : 0;
    }

    static int listsOk(Context c) {
        int n = 0;
        for (String[] l : LISTS) if (new File(dir(c), l[0] + ".txt").exists()) n++;
        return n;
    }

    /** Charge les domaines déjà compilés, sinon la liste de secours intégrée. */
    static synchronized void load(Context c) {
        Set<String> b = new HashSet<>(), a = new HashSet<>();
        File compiled = new File(dir(c), "domains.txt");
        try (InputStream in = compiled.exists() ? new FileInputStream(compiled) : c.getAssets().open("builtin-filters.txt")) {
            parse(in, b, a);
        } catch (IOException ignored) {}
        block = b;
        allow = a;
    }

    /** Télécharge toutes les listes puis compile domains.txt. Renvoie un message pour l'utilisateur. */
    static String update(Context c) {
        int ok = 0;
        for (String[] l : LISTS) {
            try {
                HttpURLConnection h = (HttpURLConnection) new URL(l[1]).openConnection();
                h.setConnectTimeout(15000);
                h.setReadTimeout(30000);
                h.setRequestProperty("User-Agent", "BoxStreamz");
                if (h.getResponseCode() != 200) continue;
                byte[] body;
                try (InputStream in = h.getInputStream()) {
                    body = Data.readAll(in, 32 * 1024 * 1024);
                }
                try (FileOutputStream out = new FileOutputStream(new File(dir(c), l[0] + ".txt"))) {
                    out.write(body);
                }
                ok++;
            } catch (IOException ignored) {}
        }
        Set<String> b = new HashSet<>(), a = new HashSet<>();
        for (String[] l : LISTS) {
            File f = new File(dir(c), l[0] + ".txt");
            if (!f.exists()) continue;
            try (InputStream in = new FileInputStream(f)) {
                parse(in, b, a);
            } catch (IOException ignored) {}
        }
        try (InputStream in = c.getAssets().open("builtin-filters.txt")) {
            parse(in, b, a);
        } catch (IOException ignored) {}
        StringBuilder sb = new StringBuilder(b.size() * 22);
        for (String d : b) sb.append("||").append(d).append("^\n");
        for (String d : a) sb.append("@@||").append(d).append("^\n");
        Data.writeText(new File(dir(c), "domains.txt"), sb.toString());
        block = b;
        allow = a;
        return ok == LISTS.length
                ? "Listes de filtres à jour (" + ok + " listes)"
                : ok + " listes sur " + LISTS.length + " mises à jour";
    }

    private static void parse(InputStream in, Set<String> b, Set<String> a) throws IOException {
        BufferedReader r = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8));
        String line;
        while ((line = r.readLine()) != null) {
            line = line.trim();
            if (line.isEmpty() || line.charAt(0) == '!' || line.charAt(0) == '#' || line.charAt(0) == '[') continue;
            // Format hosts : « 0.0.0.0 domaine » ou « 127.0.0.1 domaine »
            if (line.startsWith("0.0.0.0 ") || line.startsWith("127.0.0.1 ")) {
                String d = line.substring(line.indexOf(' ') + 1).trim();
                int sp = d.indexOf(' ');
                if (sp > 0) d = d.substring(0, sp);
                if (isDomain(d) && !d.equals("localhost")) b.add(d.toLowerCase(Locale.ROOT));
                continue;
            }
            boolean exception = line.startsWith("@@||");
            if (!exception && !line.startsWith("||")) continue;
            String rest = line.substring(exception ? 4 : 2);
            int caret = rest.indexOf('^');
            if (caret <= 0) continue;
            String d = rest.substring(0, caret);
            String tail = rest.substring(caret + 1);
            if (!tail.isEmpty()) {
                if (tail.charAt(0) != '$') continue; // chemin après le domaine : règle d'URL, pas de domaine
                boolean usable = true;
                for (String opt : tail.substring(1).split(",")) {
                    if (!OK_OPTS.contains(opt.trim().toLowerCase(Locale.ROOT))) { usable = false; break; }
                }
                if (!usable) continue;
            }
            if (!isDomain(d)) continue;
            (exception ? a : b).add(d.toLowerCase(Locale.ROOT));
        }
    }

    private static boolean isDomain(String d) {
        if (d.length() < 4 || d.indexOf('.') < 0) return false;
        for (int i = 0; i < d.length(); i++) {
            char ch = d.charAt(i);
            if (!(ch >= 'a' && ch <= 'z' || ch >= 'A' && ch <= 'Z' || ch >= '0' && ch <= '9' || ch == '.' || ch == '-' || ch == '_')) return false;
        }
        return true;
    }

    /** Requête vers un domaine de pub ou de pistage ? Le site de l'app lui-même n'est jamais bloqué. */
    static boolean blocked(String host, List<String> appSites) {
        if (host == null) return false;
        String site = Data.site(host);
        if (appSites.contains(site)) return false;
        Set<String> b = block, a = allow;
        String h = host;
        while (true) {
            if (a.contains(h)) return false;
            if (b.contains(h)) return true;
            int dot = h.indexOf('.');
            if (dot < 0 || h.indexOf('.', dot + 1) < 0) return false;
            h = h.substring(dot + 1);
        }
    }
}
