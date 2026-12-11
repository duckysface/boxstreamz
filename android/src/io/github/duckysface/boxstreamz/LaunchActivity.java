package io.github.duckysface.boxstreamz;

import android.app.Activity;
import android.os.Bundle;
import android.widget.Toast;

/** Raccourci de l'écran d'accueil : ouvre (ou réveille) l'app sans passer par le store. */
public class LaunchActivity extends Activity {
    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        String id = getIntent().getStringExtra(WebActivity.EXTRA_APP);
        if (id != null && Data.app(this, id) != null) Slots.launch(this, id);
        else Toast.makeText(this, "Cette app n'est plus installée", Toast.LENGTH_SHORT).show();
        finish();
    }
}
