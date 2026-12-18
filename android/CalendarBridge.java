package local.filter;

import static local.filter.Core.*;

import android.Manifest;
import android.app.Activity;
import android.content.*;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.provider.CalendarContract;
import java.text.DateFormat;
import java.util.*;
import org.json.*;

final class CalendarBridge {
  static boolean canRead(Context c) {
    return c.checkSelfPermission(Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED;
  }

  static boolean canWrite(Context c) {
    return c.checkSelfPermission(Manifest.permission.WRITE_CALENDAR) == PackageManager.PERMISSION_GRANTED;
  }

  static JSONObject list(Context c, long startMs, long endMs) throws Exception {
    if (!canRead(c)) {
      return j("ok", false, "error", "Calendar read permission is not granted yet.");
    }
    if (startMs <= 0) startMs = System.currentTimeMillis();
    if (endMs <= startMs) endMs = startMs + 7L * 86_400_000L;
    JSONArray events = new JSONArray();
    Uri.Builder b = CalendarContract.Instances.CONTENT_URI.buildUpon();
    ContentUris.appendId(b, startMs);
    ContentUris.appendId(b, endMs);
    String[] cols = {
      CalendarContract.Instances.EVENT_ID,
      CalendarContract.Instances.TITLE,
      CalendarContract.Instances.BEGIN,
      CalendarContract.Instances.END,
      CalendarContract.Instances.EVENT_LOCATION
    };
    DateFormat df = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT);
    try (Cursor q = c.getContentResolver().query(b.build(), cols, null, null, CalendarContract.Instances.BEGIN + " ASC")) {
      while (q != null && q.moveToNext() && events.length() < 50) {
        long s = q.getLong(2), e = q.getLong(3);
        events.put(j(
          "id", q.getLong(0),
          "title", q.isNull(1) ? "(No title)" : q.getString(1),
          "start", s,
          "end", e,
          "location", q.isNull(4) ? "" : q.getString(4),
          "when", df.format(new Date(s))
        ));
      }
    }
    return j("ok", true, "events", events, "canWrite", canWrite(c));
  }

  static JSONObject freeBusy(Context c, long startMs, long endMs) throws Exception {
    JSONObject res = list(c, startMs, endMs);
    if (!res.optBoolean("ok")) return res;
    JSONArray evs = res.getJSONArray("events");
    res.put("busyCount", evs.length());
    res.put("free", evs.length() == 0);
    return res;
  }

  static long writableCalendarId(Context c) {
    String[] cols = {CalendarContract.Calendars._ID, CalendarContract.Calendars.CALENDAR_ACCESS_LEVEL, CalendarContract.Calendars.IS_PRIMARY};
    long fallback = -1;
    try (Cursor q = c.getContentResolver().query(CalendarContract.Calendars.CONTENT_URI, cols, null, null, null)) {
      while (q != null && q.moveToNext()) {
        long id = q.getLong(0);
        int access = q.getInt(1);
        int primary = q.getInt(2);
        if (access >= CalendarContract.Calendars.CAL_ACCESS_CONTRIBUTOR) {
          if (primary == 1) return id;
          if (fallback < 0) fallback = id;
        }
      }
    }
    return fallback;
  }

  static JSONObject create(Context c, String title, long startMs, long endMs, String location, String description) throws Exception {
    if (!canWrite(c)) {
      return j("ok", false, "needsPermission", true, "error", "Calendar write permission is required. Please allow Calendar access and try again.");
    }
    long calId = writableCalendarId(c);
    if (calId < 0) {
      return j("ok", false, "error", "No writable calendar account found on this device. Use Open Calendar app instead.");
    }
    if (endMs <= startMs) endMs = startMs + 3_600_000L;
    ContentValues cv = new ContentValues();
    cv.put(CalendarContract.Events.CALENDAR_ID, calId);
    cv.put(CalendarContract.Events.TITLE, title);
    cv.put(CalendarContract.Events.DTSTART, startMs);
    cv.put(CalendarContract.Events.DTEND, endMs);
    cv.put(CalendarContract.Events.EVENT_TIMEZONE, TimeZone.getDefault().getID());
    if (location != null && !location.isEmpty()) cv.put(CalendarContract.Events.EVENT_LOCATION, location);
    if (description != null && !description.isEmpty()) cv.put(CalendarContract.Events.DESCRIPTION, description);
    Uri uri = c.getContentResolver().insert(CalendarContract.Events.CONTENT_URI, cv);
    if (uri == null) return j("ok", false, "error", "Calendar provider rejected the event.");
    return j("ok", true, "eventId", ContentUris.parseId(uri), "calendarId", calId);
  }

  static void openInsert(Activity a, String title, long startMs, long endMs, String location) {
    Intent i = new Intent(Intent.ACTION_INSERT)
      .setData(CalendarContract.Events.CONTENT_URI)
      .putExtra(CalendarContract.Events.TITLE, title == null ? "" : title);
    if (location != null && !location.isEmpty()) i.putExtra(CalendarContract.Events.EVENT_LOCATION, location);
    if (startMs > 0) {
      i.putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, startMs);
      i.putExtra(CalendarContract.EXTRA_EVENT_END_TIME, endMs > startMs ? endMs : startMs + 3_600_000L);
    }
    try {
      a.startActivity(i);
    } catch (Exception e) {
      a.startActivity(Intent.createChooser(i, "Add to Calendar"));
    }
  }
}
