package local.denkink;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Binder;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;

/** Hands the files of the app under its old name to the one under the new name. It changes nothing. See `build.sh`. */
public class Give extends ContentProvider {
    /** Only for an app that is signed with the same key. */
    private void check() {
        int who = Binder.getCallingUid();
        if (who == Process.myUid()) return;
        int same = getContext().getPackageManager().checkSignatures(who, Process.myUid());
        if (same != android.content.pm.PackageManager.SIGNATURE_MATCH) throw new SecurityException("not for you");
    }

    /** The two folders in which something is that has to come along. */
    private File root(String name) {
        return name.equals("files") ? getContext().getFilesDir() : getContext().getNoBackupFilesDir();
    }

    private void list(String at, File folder, MatrixCursor out) {
        File[] all = folder.listFiles();
        if (all == null) return;
        for (File f : all) {
            String path = at + "/" + f.getName();
            if (f.isDirectory()) list(path, f, out);
            else out.addRow(new Object[] {path, f.length(), f.lastModified()});
        }
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String what, String[] args, String order) {
        check();
        MatrixCursor out = new MatrixCursor(new String[] {"path", "size", "changed"});
        for (String name : new String[] {"files", "no_backup"}) list(name, root(name), out);
        return out;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        check();
        String path = uri.getPath().substring(1);
        int end = path.indexOf('/');
        if (end < 0 || !mode.equals("r")) throw new FileNotFoundException(path);
        File root = root(path.substring(0, end));
        File file = new File(root, path.substring(end + 1));
        try {
            if (!file.getCanonicalPath().startsWith(root.getCanonicalPath() + "/")) throw new FileNotFoundException(path);
        } catch (IOException e) {
            throw new FileNotFoundException(path);
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri uri) {
        return null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri uri, String what, String[] args) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri uri, ContentValues values, String what, String[] args) {
        throw new UnsupportedOperationException();
    }
}
