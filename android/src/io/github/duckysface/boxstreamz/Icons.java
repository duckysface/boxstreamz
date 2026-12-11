package io.github.duckysface.boxstreamz;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;

import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Icône d'une app : la plus grande icône déclarée par le site, sinon apple-touch-icon.png puis favicon.ico. */
final class Icons {
    private Icons() {}

    private static final Pattern LINK = Pattern.compile("<link\\b[^>]*>", Pattern.CASE_INSENSITIVE);

    static boolean fetch(Context c, String id, String pageUrl) {
        String html = "";
        try {
            html = new String(get(pageUrl, 3 * 1024 * 1024), StandardCharsets.UTF_8);
        } catch (IOException ignored) {}
        for (String u : candidates(pageUrl, html)) {
            try {
                byte[] b = get(u, 2 * 1024 * 1024);
                Bitmap bmp = BitmapFactory.decodeByteArray(b, 0, b.length);
                if (bmp == null || bmp.getWidth() < 16) continue;
                Bitmap out = Bitmap.createScaledBitmap(bmp, 256, 256, true);
                try (FileOutputStream f = new FileOutputStream(Data.icon(c, id))) {
                    out.compress(Bitmap.CompressFormat.PNG, 100, f);
                }
                return true;
            } catch (IOException | RuntimeException ignored) {}
        }
        return false;
    }

    private static byte[] get(String url, int limit) throws IOException {
        HttpURLConnection h = (HttpURLConnection) new URL(url).openConnection();
        h.setConnectTimeout(10000);
        h.setReadTimeout(15000);
        h.setInstanceFollowRedirects(true);
        h.setRequestProperty("User-Agent", "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Mobile Safari/537.36");
        if (h.getResponseCode() != 200) throw new IOException("http " + h.getResponseCode());
        try (InputStream in = h.getInputStream()) {
            return Data.readAll(in, limit);
        }
    }

    private static String attr(String tag, String name) {
        Matcher m = Pattern.compile("\\b" + name + "\\s*=\\s*(\"([^\"]*)\"|'([^']*)'|([^\\s>]+))", Pattern.CASE_INSENSITIVE).matcher(tag);
        if (!m.find()) return null;
        return m.group(2) != null ? m.group(2) : m.group(3) != null ? m.group(3) : m.group(4);
    }

    private static List<String> candidates(String pageUrl, String html) {
        List<int[]> sizes = new ArrayList<>();
        List<String> urls = new ArrayList<>();
        Matcher m = LINK.matcher(html);
        while (m.find()) {
            String tag = m.group();
            String rel = attr(tag, "rel");
            String href = attr(tag, "href");
            if (rel == null || href == null || !rel.toLowerCase(Locale.ROOT).contains("icon")) continue;
            if (href.endsWith(".svg") || href.startsWith("data:")) continue;
            int size = rel.toLowerCase(Locale.ROOT).contains("apple") ? 180 : 32;
            String sz = attr(tag, "sizes");
            if (sz != null) {
                try {
                    size = Integer.parseInt(sz.toLowerCase(Locale.ROOT).split("x")[0].trim());
                } catch (NumberFormatException ignored) {}
            }
            try {
                urls.add(URI.create(pageUrl).resolve(href.replace("&amp;", "&")).toString());
                sizes.add(new int[]{size, urls.size() - 1});
            } catch (IllegalArgumentException ignored) {}
        }
        sizes.sort((a, b) -> b[0] - a[0]);
        List<String> out = new ArrayList<>();
        for (int[] s : sizes) out.add(urls.get(s[1]));
        try {
            URI u = URI.create(pageUrl);
            String origin = u.getScheme() + "://" + u.getAuthority();
            out.add(origin + "/apple-touch-icon.png");
            out.add(origin + "/favicon.ico");
        } catch (IllegalArgumentException ignored) {}
        return out;
    }
}
