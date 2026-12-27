package app.denkink;

import android.app.Activity;
import android.app.ActivityManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfo;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.Process;
import android.view.Gravity;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;

/**
 * Takes over what `Give` has. It runs in a process of its own, because the app must not be at work meanwhile. Whatever the
 * new app has already is put aside and not deleted. Only in an app that was built with `--with-move`.
 */
public class Take extends Activity {
    private static final String OLD = "local.denkink";
    private TextView words;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        words = new TextView(this);
        words.setTextSize(18);
        words.setGravity(Gravity.CENTER);
        int room = (int) (28 * getResources().getDisplayMetrics().density);
        words.setPadding(room, room, room, room);
        words.setText("Your drawings are on their way…");
        setContentView(words);
        if (state != null) return;
        new Thread(() -> {
            String done;
            boolean good = false;
            try {
                done = "There are " + take() + " drawings here now.\n\nLook whether everything is there. Then you can uninstall "
                        + "the old Denkink.\n\nTap to begin.";
                good = true;
            } catch (Exception e) {
                done = "That did not work, and nothing was changed:\n\n" + e.getMessage();
            }
            String said = done;
            boolean begins = good;
            runOnUiThread(() -> {
                words.setText(said);
                if (begins) words.setOnClickListener(v -> {
                    startActivity(new Intent(this, DenkinkActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                    finish();
                });
            });
        }).start();
    }

    private int take() throws IOException {
        PackageManager all = getPackageManager();
        ProviderInfo from = all.resolveContentProvider(OLD + ".move", 0);
        if (from == null || !from.packageName.equals(OLD)) throw new IOException("The old Denkink is not here.");
        if (all.checkSignatures(OLD, getPackageName()) != PackageManager.SIGNATURE_MATCH) {
            throw new IOException("The old Denkink is signed with another key.");
        }
        File home = getDataDir();
        File coming = new File(home, "coming");
        remove(coming);
        int drawings = 0;
        Uri base = Uri.parse("content://" + OLD + ".move");
        try (Cursor c = getContentResolver().query(base, null, null, null, null)) {
            if (c == null) throw new IOException("The old Denkink does not answer.");
            while (c.moveToNext()) {
                String path = c.getString(0);
                File to = new File(coming, path);
                if (!to.getCanonicalPath().startsWith(coming.getCanonicalPath() + "/")) throw new IOException(path);
                File folder = to.getParentFile();
                if (!folder.isDirectory() && !folder.mkdirs()) throw new IOException("There is no room for " + path);
                Uri one = base.buildUpon().appendPath(path.substring(0, path.indexOf('/')))
                        .appendEncodedPath(Uri.encode(path.substring(path.indexOf('/') + 1), "/")).build();
                try (InputStream in = getContentResolver().openInputStream(one); FileOutputStream out = new FileOutputStream(to)) {
                    byte[] part = new byte[1 << 16];
                    for (int n; (n = in.read(part)) > 0; ) out.write(part, 0, n);
                    out.getFD().sync();
                }
                if (to.length() != c.getLong(1)) throw new IOException(path + " is not whole.");
                to.setLastModified(c.getLong(2));
                if (path.startsWith("files/Denkink/") && path.endsWith(".strokes") && path.indexOf('/', 14) < 0) drawings++;
            }
        }
        if (drawings == 0) throw new IOException("There are no drawings in the old Denkink.");
        // From here on nobody else may write.
        for (ActivityManager.RunningAppProcessInfo p : getSystemService(ActivityManager.class).getRunningAppProcesses()) {
            if (p.uid == Process.myUid() && p.pid != Process.myPid()) Process.killProcess(p.pid);
        }
        File before = new File(home, "before-" + System.currentTimeMillis());
        if (!before.mkdirs()) throw new IOException("There is no room.");
        String[] both = {"files", "no_backup"};
        for (String name : both) {
            File here = new File(home, name), there = new File(before, name), come = new File(coming, name);
            if (!come.exists()) continue;
            if (here.exists() && !here.renameTo(there) || !come.renameTo(here)) {
                // Everything back as it was.
                for (String back : both) {
                    File was = new File(before, back), now = new File(home, back);
                    if (was.exists()) {
                        remove(now);
                        was.renameTo(now);
                    }
                }
                throw new IOException(name + " could not be put into its place.");
            }
        }
        remove(coming);
        return drawings;
    }

    private static void remove(File f) {
        File[] all = f.listFiles();
        if (all != null) for (File one : all) remove(one);
        f.delete();
    }
}
