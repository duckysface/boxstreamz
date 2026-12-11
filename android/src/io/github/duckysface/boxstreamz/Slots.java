package io.github.duckysface.boxstreamz;

import android.app.Activity;
import android.app.ActivityManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Process;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.util.List;

/**
 * Chaque app ouverte occupe un « emplacement » : une activité Web0..Web7 dans son propre processus
 * et sa propre tâche (visible dans les apps récentes, comme une vraie app). Un processus = un navigateur :
 * le dossier de données de la vue web porte l'identifiant de l'app, donc sa session reste à elle.
 */
final class Slots {
    private Slots() {}

    static final int COUNT = 8;
    private static final Class<?>[] CLASSES = {Web0.class, Web1.class, Web2.class, Web3.class, Web4.class, Web5.class, Web6.class, Web7.class};

    private static File file(Context c) { return new File(Data.root(c), "slots.json"); }

    /** [{app, used}] par emplacement. */
    private static JSONArray table(Context c) {
        String s = Data.readText(file(c));
        JSONArray t = null;
        try {
            if (s != null) t = new JSONArray(s);
        } catch (JSONException ignored) {}
        if (t == null || t.length() != COUNT) {
            t = new JSONArray();
            for (int i = 0; i < COUNT; i++) t.put(new JSONObject());
        }
        return t;
    }

    private static String procName(Context c, int slot) { return c.getPackageName() + ":s" + slot; }

    private static int pid(Context c, int slot) {
        ActivityManager am = (ActivityManager) c.getSystemService(Context.ACTIVITY_SERVICE);
        List<ActivityManager.RunningAppProcessInfo> ps = am.getRunningAppProcesses();
        if (ps == null) return 0;
        String n = procName(c, slot);
        for (ActivityManager.RunningAppProcessInfo p : ps) if (n.equals(p.processName)) return p.pid;
        return 0;
    }

    private static ActivityManager.AppTask task(Context c, int slot) {
        ActivityManager am = (ActivityManager) c.getSystemService(Context.ACTIVITY_SERVICE);
        String cls = CLASSES[slot].getName();
        for (ActivityManager.AppTask t : am.getAppTasks()) {
            try {
                ComponentName cn = t.getTaskInfo().baseActivity;
                if (cn == null) cn = t.getTaskInfo().baseIntent.getComponent();
                if (cn != null && cls.equals(cn.getClassName())) return t;
            } catch (RuntimeException ignored) {}
        }
        return null;
    }

    private static int slotOf(JSONArray t, String appId) {
        for (int i = 0; i < COUNT; i++) if (appId.equals(t.optJSONObject(i).optString("app"))) return i;
        return -1;
    }

    /** L'app est-elle ouverte (au premier plan ou en veille dans les apps récentes) ? */
    static synchronized boolean running(Context c, String appId) {
        int s = slotOf(table(c), appId);
        return s >= 0 && (pid(c, s) != 0 || task(c, s) != null);
    }

    /** Ferme complètement l'app : tâche retirée des apps récentes et processus arrêté. */
    static synchronized void quit(Context c, String appId) {
        int s = slotOf(table(c), appId);
        if (s >= 0) stop(c, s);
    }

    private static void stop(Context c, int s) {
        ActivityManager.AppTask t = task(c, s);
        if (t != null) {
            t.finishAndRemoveTask(); // l'app se termine d'elle-même (et arrête son processus)
            try {
                Thread.sleep(700);
            } catch (InterruptedException ignored) {}
        }
        int p = pid(c, s);
        if (p != 0) Process.killProcess(p);
    }

    /** Ouvre (ou réveille) l'app dans son emplacement. */
    static synchronized void launch(Context c, String appId) {
        JSONArray t = table(c);
        int s = slotOf(t, appId);
        if (s < 0) {
            // Un emplacement libre, sinon celui utilisé il y a le plus longtemps (son app est fermée).
            long oldest = Long.MAX_VALUE;
            for (int i = 0; i < COUNT; i++) {
                JSONObject o = t.optJSONObject(i);
                boolean busy = !o.optString("app").isEmpty() && (pid(c, i) != 0 || task(c, i) != null);
                long used = busy ? o.optLong("used") : 0;
                if (used < oldest) { oldest = used; s = i; }
            }
            stop(c, s); // l'ancien occupant n'avait pas la même session : son processus doit repartir de zéro
        }
        try {
            t.put(s, new JSONObject().put("app", appId).put("used", System.currentTimeMillis()));
        } catch (JSONException ignored) {}
        Data.writeText(file(c), t.toString());

        Intent i = new Intent(c, CLASSES[s]);
        i.putExtra(WebActivity.EXTRA_APP, appId);
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (!(c instanceof Activity)) i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        c.startActivity(i);
    }

    /** App supprimée : son emplacement est libéré. */
    static synchronized void forget(Context c, String appId) {
        JSONArray t = table(c);
        int s = slotOf(t, appId);
        if (s < 0) return;
        stop(c, s);
        try {
            t.put(s, new JSONObject());
        } catch (JSONException ignored) {}
        Data.writeText(file(c), t.toString());
    }
}
