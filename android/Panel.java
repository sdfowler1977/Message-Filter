package local.filter;

import static local.filter.Core.*;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.graphics.*;
import android.graphics.drawable.*;
import android.net.Uri;
import android.os.*;
import android.provider.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.text.DateFormat;
import java.util.*;
import org.json.*;

public class Panel extends Activity {
  static final int BG = 0xff061321,
      CARD = 0xff14263b,
      EDGE = 0xff284159,
      INK = 0xffeef5fc,
      SOFT = 0xffaec2d8,
      AQUA = 0xff6ddbf0;
  static final int[] tint = {0xff97ccff, 0xffedc487, 0xffb9afff, 0xff83e4c1, 0xffffa6a5};
  LinearLayout root, body;
  String page = "Inbox", filter = "", thread = "", threadSource = "", search = "", pw = "";
  int offset = 0;
  boolean active = false;

  interface Task {
    void run() throws Exception;
  }

  interface Job {
    String run() throws Exception;
  }

  void safe(Task t) {
    try {
      t.run();
    } catch (Exception e) {
      toast(e.getMessage());
    }
  }

  void toast(String msg) {
    Toast.makeText(this, msg == null ? "Unavailable" : msg, Toast.LENGTH_LONG).show();
  }

  void background(Job job) {
    toast("Working…");
    io.execute(
        () -> {
          try {
            String msg = job.run();
            runOnUiThread(
                () -> {
                  if (!isDestroyed()) {
                    show();
                    toast(msg);
                  }
                });
          } catch (Exception e) {
            error(this, e);
            runOnUiThread(() -> toast(e.toString()));
          }
        });
  }

  int dp(int x) {
    return Math.round(x * getResources().getDisplayMetrics().density);
  }

  LinearLayout box(boolean horizontal) {
    LinearLayout l = new LinearLayout(this);
    l.setOrientation(horizontal ? 0 : 1);
    l.setGravity(horizontal ? Gravity.CENTER_VERTICAL : Gravity.START);
    return l;
  }

  GradientDrawable surface(int fill, int radius) {
    GradientDrawable d = new GradientDrawable();
    d.setCornerRadius(dp(radius));
    d.setColor(fill);
    d.setStroke(dp(1), fill == AQUA ? AQUA : EDGE);
    return d;
  }

  TextView label(String t, int size, int color) {
    TextView v = new TextView(this);
    v.setText(t);
    v.setTextSize(size);
    v.setTextColor(color);
    v.setPadding(dp(8), dp(5), dp(8), dp(5));
    v.setLineSpacing(dp(2), 1);
    return v;
  }

  TextView button(String name, boolean chosen, Task fn) {
    TextView b = label(name, 14, chosen ? BG : INK);
    b.setTypeface(Typeface.DEFAULT_BOLD);
    b.setMinHeight(dp(46));
    b.setGravity(Gravity.CENTER);
    b.setBackground(
        new RippleDrawable(
            android.content.res.ColorStateList.valueOf(0x446ddbf0),
            surface(chosen ? AQUA : CARD, 22),
            null));
    b.setOnClickListener(v -> safe(fn));
    b.setFocusable(true);
    return b;
  }

  ImageButton iconButton(String name, String description, Task fn) {
    ImageButton b = new ImageButton(this);
    b.setImageResource(getResources().getIdentifier(name, "drawable", getPackageName()));
    b.setContentDescription(description);
    b.setTooltipText(description);
    b.setColorFilter(INK);
    b.setPadding(dp(12), dp(12), dp(12), dp(12));
    b.setBackground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x446ddbf0),
        null, surface(Color.WHITE, 24)));
    b.setOnClickListener(v -> safe(fn));
    return b;
  }

  void divider(LinearLayout parent) {
    View line = new View(this);
    line.setBackgroundColor(EDGE);
    parent.addView(line, new LinearLayout.LayoutParams(-1, dp(1)));
  }

  void weight(LinearLayout parent, View view) {
    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, -2, 1);
    lp.setMargins(dp(2), dp(2), dp(2), dp(2));
    parent.addView(view, lp);
  }

  void add(LinearLayout parent, View view) {
    LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
    lp.setMargins(dp(2), dp(3), dp(2), dp(3));
    parent.addView(view, lp);
  }

  void item(LinearLayout l, String title, Task fn) {
    add(l, button(title, false, fn));
  }

  EditText field(String hint, String value) {
    EditText e = new EditText(this);
    e.setHint(hint);
    e.setText(value);
    e.setHintTextColor(SOFT);
    e.setTextColor(INK);
    e.setTextSize(16);
    e.setMaxLines(6);
    e.setMinHeight(dp(50));
    e.setBackground(surface(BG, 15));
    e.setPadding(dp(12), dp(10), dp(12), dp(10));
    return e;
  }

  void toggle(LinearLayout l, String key, String title, boolean def) {
    Switch sw = new Switch(this);
    sw.setText(title);
    sw.setTextColor(INK);
    sw.setTextSize(16);
    sw.setMinHeight(dp(48));
    sw.setChecked(p.getBoolean(key, def));
    sw.setOnCheckedChangeListener(
        (v, b) -> {
          p.edit().putBoolean(key, b).apply();
          show();
        });
    add(l, sw);
  }

  LinearLayout sheet() {
    LinearLayout l = box(false);
    l.setPadding(dp(16), dp(15), dp(16), dp(16));
    l.setBackground(surface(BG, 18));
    return l;
  }

  Dialog popup(String name, LinearLayout l) {
    Dialog d = new Dialog(this);
    d.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    d.requestWindowFeature(Window.FEATURE_NO_TITLE);
    LinearLayout top = box(true);
    TextView title = label(name, 20, INK);
    title.setTypeface(Typeface.DEFAULT_BOLD);
    weight(top, title);
    top.addView(button(" Close ", false, d::dismiss));
    l.addView(top, 0);
    ScrollView sc = new ScrollView(this);
    sc.addView(l);
    d.setContentView(sc);
    d.getWindow().setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
    d.show();
    d.getWindow()
        .setLayout(Math.min(dp(550), getResources().getDisplayMetrics().widthPixels - dp(22)), -2);
    return d;
  }

  void text(String title, String msg) {
    LinearLayout l = sheet();
    TextView t = label(msg, 16, INK);
    t.setTextIsSelectable(true);
    l.addView(t);
    popup(title, l);
  }

  void choose(String title, String[] names, java.util.function.IntConsumer f) {
    LinearLayout l = sheet();
    Dialog d = popup(title, l);
    for (int i = 0; i < names.length; i++) {
      int n = i;
      item(
          l,
          names[i],
          () -> {
            d.dismiss();
            f.accept(n);
          });
    }
  }

  void confirm(String name, String message, Task action) {
    LinearLayout l = sheet();
    l.addView(label(message, 16, INK));
    Dialog d = popup(name, l);
    add(
        l,
        button(
            "Apply",
            true,
            () -> {
              d.dismiss();
              action.run();
            }));
  }

  BroadcastReceiver receiver =
      new BroadcastReceiver() {
        public void onReceive(Context c, Intent i) {
          show();
        }
      };

  public void onCreate(Bundle state) {
    super.onCreate(state);
    init(this);
    getWindow().setStatusBarColor(BG);
    getWindow().setNavigationBarColor(BG);
    getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    root = box(false);
    root.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
        new int[] {BG, 0xff0b1e2d, 0xff050f1b}));
    root.setPadding(dp(12), dp(6), dp(12), dp(8));
    if (Build.VERSION.SDK_INT >= 35)
      root.setOnApplyWindowInsetsListener(
          (v, w) -> {
            android.graphics.Insets in =
                w.getInsets(
                    WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout()
                        | WindowInsets.Type.ime());
            v.setPadding(in.left + dp(12), in.top + dp(6), in.right + dp(12), in.bottom + dp(8));
            return w;
          });
    setContentView(root);
    if (state != null) {
      page = state.getString("page", "Inbox");
      filter = state.getString("filter", "");
      offset = state.getInt("offset");
      search = state.getString("search", "");
    }
    long id = this instanceof Notice ? getIntent().getLongExtra("row", -1) : -1;
    if (id > 0 && state == null) safe(() -> detail(id));
    else if (Intent.ACTION_SENDTO.equals(getIntent().getAction())
        && getIntent().getData() != null) {
      String addr = getIntent().getData().getSchemeSpecificPart().split("\\?", -1)[0];
      compose(addr, getIntent().getStringExtra("sms_body"));
    } else if (!on("intro")) {
      p.edit().putBoolean("intro", true).apply();
      setup();
    }
  }

  public void onSaveInstanceState(Bundle b) {
    super.onSaveInstanceState(b);
    b.putString("page", page);
    b.putString("filter", filter);
    b.putString("search", search);
    b.putInt("offset", offset);
  }

  public void onResume() {
    super.onResume();
    active = true;
    Smart.visible = true;
    MmsText.resume(this);
    Smart.drain(this);
    IntentFilter f = new IntentFilter("local.filter.UPDATE");
    if (Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, f, Context.RECEIVER_NOT_EXPORTED);
    else registerReceiver(receiver, f);
    show();
    if ("local.filter.REVIEWS".equals(getIntent().getAction())) {
      getIntent().setAction(null);
      safe(this::reviewPanel);
    }
  }

  public void onPause() {
    active = false;
    Smart.visible = false;
    ReviewJob.scheduleIfNeeded(this);
    unregisterReceiver(receiver);
    super.onPause();
  }

  public void onBackPressed() {
    if (!thread.isEmpty() || !filter.isEmpty() || !search.isEmpty() || !page.equals("Inbox"))
      nav("Inbox");
    else super.onBackPressed();
  }

  void smsRole() {
    android.app.role.RoleManager rm = getSystemService(android.app.role.RoleManager.class);
    if (!rm.isRoleAvailable(android.app.role.RoleManager.ROLE_SMS)) {
      toast("No SMS role on this device");
      return;
    }
    if (Delivery.primary(this)) {
      startActivity(new Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS));
      return;
    }
    confirm(
        "Default SMS app",
        "Receive and send SMS here. This mode handles text messages only. MMS attachments and RCS"
            + " are not supported. Keep your current default for multimedia messaging.",
        () ->
            startActivityForResult(
                rm.createRequestRoleIntent(android.app.role.RoleManager.ROLE_SMS), 21));
  }

  void compose(String to, String draft) {
    LinearLayout l = sheet();
    Dialog d = popup("New SMS", l);
    EditText recipient = field("Phone number", to), message = field("Message", draft);
    recipient.setInputType(3);
    add(l, recipient);
    add(l, message);
    item(
        l,
        Delivery.primary(this) ? "Review SMS" : "Open SMS app",
        () -> {
          String n = recipient.getText().toString().trim(), b = message.getText().toString();
          if (!Delivery.primary(this)) {
            startActivity(
                new Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", n, null))
                    .putExtra("sms_body", b));
            return;
          }
          if (!granted("SEND_SMS")) {
            requestPermissions(new String[] {"android.permission.SEND_SMS"}, 22);
            return;
          }
          confirm(
              "Send to " + n + "?",
              b + "\n\nCarrier charges may apply.",
              () -> {
                Delivery.send(this, n, b);
                d.dismiss();
                nav("Inbox");
              });
        });
  }

  void nav(String where) {
    page = where;
    offset = 0;
    filter = search = thread = threadSource = "";
    show();
  }

  void show() {
    if (root == null || isDestroyed()) return;
    root.removeAllViews();
    LinearLayout top = box(true);
    top.addView(iconButton("actions", "Menu", this::menu));
    String heading = page.equals("Inbox") ? getApplicationInfo().loadLabel(getPackageManager()).toString() : page;
    TextView title = label(thread.isEmpty() ? heading : thread, 21, INK);
    title.setSingleLine();
    title.setEllipsize(TextUtils.TruncateAt.END);
    title.setTypeface(Typeface.DEFAULT_BOLD);
    weight(top, title);
    top.addView(iconButton("message", "New SMS", () -> compose("", "")));
    top.addView(iconButton("settings", "Settings", this::settings));
    add(root, top);
    divider(root);
    body = box(false);
    root.addView(body, new LinearLayout.LayoutParams(-1, 0, 1));
    LinearLayout nav = box(true);
    divider(root);
    for (String key : new String[] {"Inbox", "Junk", "Stats", "Rules"}) {
      boolean chosen = page.equals(key);
      TextView tab = button(key, false, () -> nav(key));
      tab.setTextColor(chosen ? AQUA : INK);
      tab.setSelected(chosen);
      tab.setBackground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x446ddbf0),
          chosen ? surface(CARD, 14) : null, surface(Color.WHITE, 14)));
      weight(nav, tab);
    }
    add(root, nav);
    LinearLayout bottom = box(true);
    bottom.setBackground(surface(BG, 28));
    bottom.setPadding(dp(5), dp(4), dp(5), dp(4));
    bottom.addView(button("   Test   ", false, this::test));
    weight(bottom, button("Ask about filtering", true, () -> help(null)));
    add(root, bottom);
    LinearLayout current = body;
    current.post(
        () -> {
          if (current != body) return;
          safe(
              () -> {
                if (page.equals("Stats")) stats();
                else if (page.equals("Rules")) rulesPage();
                else inbox();
              });
        });
  }

  void menu() {
    choose(
        "Workspace",
        new String[] {
          "Inbox",
          "Junk",
          "Archive",
          "Stats",
          "Rules",
          "Data",
          "Models",
          "Diagnostics",
          "Setup",
          "New SMS",
          "Default SMS app"
        },
        i -> {
          switch (i) {
            case 5:
              data();
              break;
            case 6:
              modelsPanel();
              break;
            case 7:
              diagnostics();
              break;
            case 8:
              setup();
              break;
            case 9:
              compose("", "");
              break;
            case 10:
              smsRole();
              break;
            default:
              nav(new String[] {"Inbox", "Junk", "Archive", "Stats", "Rules"}[i]);
          }
        });
  }

  int capacity(int row) {
    return Math.max(
        1,
        (body.getHeight() - dp(120))
            / (int) (dp(row) * Math.max(1, getResources().getConfiguration().fontScale)));
  }

  void pager(int count, int size) {
    LinearLayout bar = box(true);
    TextView prev =
        button(
            "Back",
            false,
            () -> {
              offset = Math.max(0, offset - size);
              show();
            });
    prev.setEnabled(offset > 0);
    prev.setAlpha(offset > 0 ? 1f : .4f);
    weight(bar, prev);
    TextView c =
        label(
            count == 0 ? "0" : (offset + 1) + "–" + Math.min(count, offset + size) + " / " + count,
            12,
            SOFT);
    c.setGravity(Gravity.CENTER);
    weight(bar, c);
    TextView next =
        button(
            "Next",
            false,
            () -> {
              offset += size;
              show();
            });
    next.setEnabled(count > offset + size);
    next.setAlpha(next.isEnabled() ? 1f : .4f);
    weight(bar, next);
    add(body, bar);
  }

  void inbox() throws Exception {
    LinearLayout controls = box(true);
    weight(
        controls, button(filter.isEmpty() ? "Filters" : filter, !filter.isEmpty(), this::inboxFilters));
    weight(
        controls,
        button(
            search.isEmpty() ? "Search" : "Clear",
            !search.isEmpty(),
            () -> {
              if (!search.isEmpty()) {
                search = "";
                offset = 0;
                show();
                return;
              }
              LinearLayout l = sheet();
              EditText e = field("Sender or message", "");
              add(l, e);
              Dialog d = popup("Search", l);
              item(
                  l,
                  "Search",
                  () -> {
                    search = e.getText().toString().trim();
                    offset = 0;
                    d.dismiss();
                    show();
                  });
            }));
    weight(
        controls,
        button(
            !thread.isEmpty() ? "Return" : on("group") ? "Threads" : "Singles",
            on("group"),
            () -> {
              if (!thread.isEmpty()) thread = threadSource = "";
              else p.edit().putBoolean("group", !on("group")).apply();
              offset = 0;
              show();
            }));
    add(body, controls);
    String where = "archived=" + (page.equals("Archive") ? 1 : 0);
    List<String> args = new ArrayList<>();
    if (page.equals("Junk")) where += " AND category=4";
    else if (page.equals("Inbox")) where += " AND category!=4";
    if (!on("hub") || get("source").equals("SMS")) where += " AND source IN ('SMS','MMS','Sent')";
    else if (get("source").equals("Chats")) where += " AND source NOT IN ('SMS','MMS','Sent')";
    if (!filter.isEmpty()) {
      if (filter.equals("Unread")) where += " AND seen=0";
      else where += " AND category=" + Arrays.asList(cats).indexOf(filter);
    }
    if (!thread.isEmpty()) {
      where += " AND sender=? AND (CASE WHEN source='Sent' THEN 'SMS' ELSE source END)=?";
      args.add(thread);
      args.add(threadSource.equals("Sent") ? "SMS" : threadSource);
    }
    if (!search.isEmpty()) {
      where += " AND (instr(lower(sender),lower(?))>0 OR instr(lower(body),lower(?))>0)";
      args.add(search);
      args.add(search);
    }
    boolean group = on("group") && thread.isEmpty();
    String sql = " FROM messages WHERE " + where;
    String[] params = args.toArray(new String[0]);
    String conversation = "CASE WHEN source='Sent' THEN 'SMS' ELSE source END";
    int count =
        query(
                "SELECT count(*) FROM (SELECT 1"
                    + sql
                    + (group ? " GROUP BY sender," + conversation : "")
                    + ")",
                params)
            .getJSONArray(0)
            .getInt(0);
    int size = capacity(102);
    if (offset >= count) offset = 0;
    String q =
        group
            ? "SELECT "
                + cols
                + ",count(*),max(printf('%020d:%020d',stamp,id))"
                + sql
                + " GROUP BY sender,"
                + conversation
            : "SELECT " + cols + ",1" + sql;
    JSONArray rows =
        query(q + " ORDER BY stamp DESC,id DESC LIMIT " + size + " OFFSET " + offset, params);
    LinearLayout list = box(false);
    body.addView(list, new LinearLayout.LayoutParams(-1, 0, 1));
    if (count == 0) {
      list.setGravity(Gravity.CENTER);
      ImageView icon = new ImageView(this);
      icon.setImageResource(getResources().getIdentifier("conversation", "drawable", getPackageName()));
      icon.setColorFilter(AQUA);
      icon.setBackground(surface(CARD, 30));
      icon.setPadding(dp(15), dp(15), dp(15), dp(15));
      list.addView(icon, new LinearLayout.LayoutParams(dp(60), dp(60)));
      TextView info =
          label(
              !granted("RECEIVE_SMS")
                  ? "Incoming SMS is off"
                  : page.equals("Junk") ? "No junk here" : "No matching messages",
              21,
              INK);
      list.addView(info);
      list.addView(
          label(
              !granted("RECEIVE_SMS")
                  ? "Try a sample in Test or enable SMS access."
                  : "Try another filter or import previous texts.",
              14,
              SOFT));
      list.addView(
          button(
              "  " + (!granted("RECEIVE_SMS") ? "Set up access" : "Data & history") + "  ",
              true,
              () -> {
                if (!granted("RECEIVE_SMS")) setup();
                else data();
              }));
    }
    for (int i = 0; i < rows.length(); i++) {
      JSONArray m = rows.getJSONArray(i);
      int cat = m.getInt(2);
      long id = m.getLong(8);
      String sender = m.getString(0), source = m.getString(4);
      int n = m.getInt(9);
      LinearLayout card = box(false);
      card.setPadding(dp(5), dp(3), dp(5), dp(3));
      card.setBackground(surface(CARD, 16));
      LinearLayout line = box(true);
      TextView who =
          label((m.getInt(6) == 0 ? "•  " : "") + sender + (n > 1 ? "  (" + n + ")" : ""), 16, INK);
      who.setSingleLine();
      who.setEllipsize(TextUtils.TruncateAt.END);
      who.setTypeface(Typeface.DEFAULT_BOLD);
      weight(line, who);
      line.addView(label(cats[cat], 13, tint[cat]));
      card.addView(line);
      TextView sample = label(m.getString(1), 14, SOFT);
      sample.setSingleLine();
      sample.setEllipsize(TextUtils.TruncateAt.END);
      card.addView(sample);
      TextView time =
          label(
              DateFormat.getDateTimeInstance(3, 3).format(new Date(m.getLong(3)))
                  + "   ·   "
                  + source,
              11,
              SOFT);
      time.setSingleLine();
      time.setPadding(dp(8), 0, dp(8), dp(3));
      card.addView(time);
      card.setFocusable(true);
      card.setOnClickListener(
          v ->
              safe(
                  () -> {
                    if (n > 1) {
                      thread = sender;
                      threadSource = source;
                      offset = 0;
                      show();
                    } else detail(id);
                  }));
      add(list, card);
    }
    if (count > size) pager(count, size);
  }

  void inboxFilters() {
    LinearLayout l = sheet();
    Dialog d = popup("Filters", l);
    for (String f :
        new String[] {
          "All", "Unread", "General", "Promotion", "Notification", "Transaction", "Junk"
        }) {
      if (page.equals("Junk") && Arrays.asList(cats).contains(f)) continue;
      item(
          l,
          f,
          () -> {
            if (f.equals("Junk") && page.equals("Inbox")) page = "Junk";
            filter = f.equals("All") ? "" : f;
            offset = 0;
            d.dismiss();
            show();
          });
    }
    if (on("hub"))
      for (String f : new String[] {"Both", "SMS", "Chats"})
        add(
            l,
            button(
                f,
                get("source").equals(f),
                () -> {
                  p.edit().putString("source", f).apply();
                  offset = 0;
                  d.dismiss();
                  show();
                }));
  }

  void detail(long id) throws Exception {
    JSONArray m = row(id);
    String sender = m.getString(0), src = m.getString(4);
    int cat = m.getInt(2);
    Core.mark(this, id, true);
    getSystemService(NotificationManager.class).cancel((int) id);
    LinearLayout l = sheet();
    Dialog d = popup(sender, l);
    d.setOnDismissListener(x -> show());
    l.addView(label(cats[cat] + "  ·  " + m.getString(5), 14, tint[cat]));
    l.addView(label(src + "  ·  " + new Date(m.getLong(3)), 12, SOFT));
    TextView msg = label(m.getString(1), 18, INK);
    msg.setTextIsSelectable(true);
    add(l, msg);
    item(
        l,
        src.equals("MMS") ? "Open messaging app" : "Open conversation",
        () -> {
          if (src.equals("MMS")) {
            String name = Telephony.Sms.getDefaultSmsPackage(this);
            Intent launch = name == null ? null : getPackageManager().getLaunchIntentForPackage(name);
            if (launch == null || Delivery.primary(this)) throw new Exception("Use your MMS messaging app");
            startActivity(launch);
            return;
          }
          if ((src.equals("SMS") || src.equals("Sent")) && Delivery.primary(this)) {
            compose(sender, "");
            return;
          }
          Intent in =
              (src.equals("SMS") || src.equals("Sent"))
                  ? new Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", sender, null))
                  : getPackageManager().getLaunchIntentForPackage(src);
          if (in == null) throw new Exception("Messaging app unavailable");
          startActivity(in);
        });
    item(
        l,
        "Correct category",
        () ->
            choose(
                "Remember similar wording",
                cats,
                k ->
                    safe(
                        () -> {
                          JSONArray learn =
                              (JSONArray) invoke("learn", "message", a(sender, m.getString(1), k));
                          db.beginTransaction();
                          try {
                            if (!learn.getString(1).isEmpty()) rule(learn);
                            db.execSQL(
                                "UPDATE messages SET category=?,reason='Your correction',archived=0"
                                    + " WHERE id=?",
                                new Object[] {k, id});
                            db.setTransactionSuccessful();
                          } finally {
                            db.endTransaction();
                          }
                          if (k == 4 && cat != 4)
                            p.edit().putInt("misses", p.getInt("misses", 0) + 1).apply();
                          d.dismiss();
                          toast("Correction saved");
                        })));
    LinearLayout choices = box(true);
    weight(choices, button("Trust", false, () -> preview(a("Trust", sender, 0))));
    weight(choices, button("Block sender", false, () -> preview(a("Sender", sender, 4))));
    add(l, choices);
    item(
        l,
        "Suggest rule",
        () -> {
          JSONArray r =
              (JSONArray)
                  invoke(
                      "suggest",
                      "message",
                      m,
                      "rows",
                      query(
                          "SELECT sender,body,category FROM messages ORDER BY stamp DESC LIMIT"
                              + " 500"));
          editor(r);
        });
    item(l, "Ask about this message", () -> help(m));
    if (on("auto") && !src.equals("Sent")) {
      TextView review = label("", 15, AQUA);
      add(l, review);
      LinearLayout actions = box(false);
      add(l, actions);
      Review reviewTask = new Review(d, m, review, actions);
      safe(() -> reviewTask.start("Review this message for spam or fraud.", true));
    }
    JSONArray held = query("SELECT subscription FROM local_sms WHERE message_id=?", "" + id);
    if (held.length() > 0)
      item(
          l,
          "Copy to system SMS inbox",
          () -> {
            if (!Delivery.primary(this))
              throw new Exception("Only the default SMS app can write to the system inbox");
            Delivery.incoming(
                this, sender, m.getString(1), m.getLong(3), held.getJSONArray(0).getInt(0));
            db.execSQL("DELETE FROM local_sms WHERE message_id=?", new Object[] {id});
            d.dismiss();
            toast("Saved to system inbox");
          });
    boolean archived = m.getInt(7) == 1;
    item(
        l,
        archived ? "Restore" : "Archive",
        () -> {
          db.execSQL(
              "UPDATE messages SET archived=? WHERE id=?", new Object[] {archived ? 0 : 1, id});
          d.dismiss();
        });
    item(
        l,
        "Mark unread",
        () -> {
          Core.mark(this, id, false);
          d.dismiss();
        });
  }

  static final String[] textArea = {"Allow", "Sales risk", "Block"};


  void areaHistory(Dialog parent) {
    background(
        () -> {
          JSONArray rows =
              query(
                  "SELECT sender,body FROM messages WHERE source IN ('SMS','MMS') ORDER BY stamp DESC LIMIT"
                      + " 1500");
          JSONArray result = (JSONArray) invoke("areas", "rows", rows);
          runOnUiThread(
              () -> {
                if (!active || !parent.isShowing()) return;
                LinearLayout l = sheet();
                Dialog d = popup("Area history", l);
                l.addView(
                    label(
                        "Last "
                            + rows.length()
                            + " texts · sorted by junk and sales before applying area rules. Tap a"
                            + " code to review its policy.",
                        14,
                        SOFT));
                if (result.length() == 0)
                  l.addView(label("No eligible phone numbers in the inbox yet.", 16, INK));
                for (int i = 0; i < result.length(); i++) {
                  JSONObject group = result.optJSONObject(i);
                  String code = group.optString("code");
                  item(
                      l,
                      code
                          + "    ·    "
                          + group.optInt("texts")
                          + " texts from "
                          + group.optInt("numbers")
                          + " numbers\n"
                          + group.optInt("junk")
                          + " junk     "
                          + group.optInt("sales")
                          + " sales     "
                          + group.optInt("other")
                          + " other",
                      () -> {
                        d.dismiss();
                        areaEdit(parent, code);
                      });
                }
              });
          return "Area history calculated locally";
        });
  }

  void ruleSwitch(LinearLayout parent, long id, boolean enabled, String title, Task edit) {
    LinearLayout line = box(true);
    TextView entry = button(title, false, edit);
    entry.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
    entry.setPadding(dp(14), dp(8), dp(14), dp(8));
    entry.setAlpha(enabled ? 1f : .58f);
    weight(line, entry);
    Switch sw = new Switch(this);
    sw.setChecked(enabled);
    sw.setContentDescription("Enable " + title);
    sw.setMinHeight(dp(48));
    sw.setOnCheckedChangeListener((v, active) -> safe(() -> {
      db.execSQL("UPDATE rules SET enabled=? WHERE id=?", new Object[] {active ? 1 : 0, id});
      entry.setAlpha(active ? 1f : .58f);
    }));
    line.addView(sw);
    add(parent, line);
  }

  void areas() throws Exception {
    LinearLayout l = sheet();
    Dialog dialog = popup("Area codes", l);
    filterSwitch(l, "areas", "Use area rules for SMS and MMS", true);
    add(l, label("Enter any North American area code. Allow keeps content filtering. Sales risk"
        + " moves unmatched texts to Promotion. Block sends texts to Junk. Trusted senders are exempt.",
        14, SOFT));
    add(l, button("Add area code", true, () -> areaEdit(dialog, "")));
    JSONArray view = query("SELECT value,category,id,enabled FROM rules WHERE kind='Area' ORDER BY value");
    if (view.length() == 0) add(l, label("No area codes configured", 16, AQUA));
    for (int i = 0; i < view.length(); i++) {
      JSONArray row = view.getJSONArray(i);
      String code = row.getString(0);
      int action = row.getInt(1);
      ruleSwitch(l, row.getLong(2), row.getInt(3) == 1, code + "   ·   "
          + textArea[action == 4 ? 2 : action], () -> areaEdit(dialog, code));
    }
    item(l, "Review area history", () -> areaHistory(dialog));
    item(l, "Test a message", this::test);
  }

  void areaEdit(Dialog parent, String code) throws Exception {
    LinearLayout l = sheet();
    Dialog d = popup("Area rule", l);
    JSONArray saved = query("SELECT category,id FROM rules WHERE kind='Area' AND value=?", code);
    boolean existing = saved.length() > 0;
    int value = existing ? saved.getJSONArray(0).getInt(0) : 0;
    EditText e = field("Three-digit area code", code);
    e.setInputType(InputType.TYPE_CLASS_NUMBER);
    e.setEnabled(!existing);
    add(l, e);
    int[] selected = {value == 4 ? 2 : value};
    LinearLayout choices = box(true);
    for (int i = 0; i < textArea.length; i++) {
      int val = i;
      weight(choices, button(textArea[i], selected[0] == i, () -> {
        selected[0] = val;
        for (int k = 0; k < choices.getChildCount(); k++) {
          TextView t = (TextView) choices.getChildAt(k);
          t.setTextColor(k == val ? BG : INK);
          t.setBackground(surface(k == val ? AQUA : CARD, 22));
        }
      }));
    }
    add(l, choices);
    add(l, button("Save and enable", true, () -> {
      String digits = e.getText().toString().trim();
      if (!existing && query("SELECT 1 FROM rules WHERE kind='Area' AND value=?", digits).length() > 0)
        throw new Exception("That area is already listed. Tap it to edit.");
      rule(a("Area", digits, selected[0] == 2 ? 4 : selected[0]));
      d.dismiss();
      parent.dismiss();
      areas();
      toast(filters().optBoolean("areas", true) ? "Saved for new texts" : "Saved · area rules are paused");
    }));
    item(l, "Preview changes", () -> previewArea(a("Area", e.getText().toString().trim(),
        selected[0] == 2 ? 4 : selected[0])));
    if (existing) item(l, "Remove " + code, () -> confirm("Remove " + code + "?",
        "New messages will use the remaining rules. Existing messages stay in place.", () -> {
          db.execSQL("DELETE FROM rules WHERE kind='Area' AND value=?", new Object[] {code});
          d.dismiss();
          parent.dismiss();
          areas();
        }));
  }

  void previewArea(JSONArray rule) throws Exception {
    invoke("validate", "rule", rule);
    background(
        () -> {
          StringBuilder samples = new StringBuilder();
          int n = bulk(false, rule, samples);
          runOnUiThread(
              () -> {
                if (active) text("Area preview", n + " changes on reclassification" + samples);
              });
          return "Preview ready";
        });
  }

  void setOption(String key, boolean value) throws Exception {
    p.edit().putString("filterOptions", filters().put(key, value).toString()).apply();
    ReviewJob.scheduleIfNeeded(this);
    if (value) Smart.drain(this);
  }

  void filterSwitch(LinearLayout l, String key, String title, boolean def) throws Exception {
    Switch sw = new Switch(this);
    sw.setText(title);
    sw.setTextColor(INK);
    sw.setMinHeight(dp(48));
    sw.setTextSize(16);
    sw.setChecked(filters().optBoolean(key, def));
    sw.setOnCheckedChangeListener((v, b) -> safe(() -> setOption(key, b)));
    add(l, sw);
  }

  static void clearRoute() {
    p.edit().remove("autoRoute").remove("autoConnection").remove("routeId").apply();
  }

  void reviewPanel() throws Exception {
    LinearLayout l=sheet();
    Dialog d=popup("Background & models",l);
    TextView info=label("",14,AQUA);
    add(l,info);
    Runnable update=new Runnable() {
      public void run() {
        if (!d.isShowing() || isDestroyed()) return;
        info.setText(ReviewJob.state(Panel.this));
        info.postDelayed(this,1500);
      }
    };
    update.run();
    filterSwitch(l,"backgroundAI","Review while app is closed",true);
    filterSwitch(l,"reviewAlerts","Notify if review is delayed",true);
    item(l,"Model server",() -> {d.dismiss();provider("Server");});
    String connection=Models.connection();
    add(l,label(connection.isEmpty() ? "No preferred connection or local only selected." : connection,14,SOFT));
    if (!connection.isEmpty()) {
      add(l,label("For future eligible messages, fallback uses the server if AICore fails or is unsure."
          + " Parallel asks both. Either sends message text and a prior-reply indicator to the selected endpoint."
          + " Phone only stops automatic server use.",14,SOFT));
      LinearLayout route=box(true);
      String[] names={"Phone only","Fallback","Parallel"};
      String[] keys={"","fallback","both"};
      for (int i=0;i<keys.length;i++) {
        final String mode=keys[i];
        weight(route,button(names[i],mode.equals(Models.autoRoute()),() -> {
          if (mode.isEmpty()) clearRoute();
          else if (!mode.equals(Models.autoRoute())) {
            if (!connection.equals(Models.connection())) throw new Exception("Connection changed. Reopen this screen.");
            p.edit().putString("autoRoute",mode).putString("autoConnection",connection)
                .putString("routeId",UUID.randomUUID().toString()).apply();
          }
          d.dismiss();reviewPanel();
        }));
      }
      add(l,route);
    }
    add(l,label("Test with a built-in recruiting ad or a reply to an application. Background tests minimize this app for at least 10 seconds.",14,SOFT));
    Switch reply=new Switch(this);
    reply.setText("Use application reply");
    reply.setTextSize(16);
    reply.setTextColor(INK);
    reply.setMinHeight(dp(48));
    add(l,reply);
    if (!connection.isEmpty()) {
      item(l,"Test fallback in background",() -> ReviewJob.test(this,"fallback",reply.isChecked()));
      item(l,"Test both in background",() -> ReviewJob.test(this,"both",reply.isChecked()));
      item(l,"Test both here",() -> ReviewJob.foregroundTest(this,reply.isChecked()));
    }
    item(l,"Test AICore in background",() -> ReviewJob.test(this,"",reply.isChecked()));
    item(l,"Check pending reviews",() -> Smart.drain(this));
    item(l,"All model settings",() -> {d.dismiss();modelsPanel();});
  }

  void smartPanel() throws Exception {
    LinearLayout l = sheet();
    Dialog dialog = popup("Smart filtering", l);
    filterSwitch(l, "smart", "Classify intent on this phone", true);
    filterSwitch(l, "conversation", "Consider my earlier replies", true);
    filterSwitch(l, "deviceIntent", "Review with AICore", true);
    item(l, "Background & models", this::reviewPanel);
    filterSwitch(l, "smartJunk", "Move likely unsolicited messages to Junk", true);
    add(l, label("Local filtering runs on arrival. Eligible unread texts get a second check. Open Background & models"
        + " to check pending reviews, retries and the optional model server.", 14, SOFT));
    if (!filters().optBoolean("automatic",true))
      add(l,label("Built-in checks are paused in Filter settings.",14,AQUA));
    add(l, label("MMS text", 17, AQUA));
    boolean enabled = MmsText.enabled(this);
    add(l, label("Keep your current messaging app as default. Monitoring saves a local copy of new"
        + " MMS text after download. It leaves the original, attachments and other apps’ alerts alone."
        + " Monitoring starts with new messages. It does not import old MMS.", 14, SOFT));
    item(l, enabled ? "Stop monitoring MMS text" : "Monitor new MMS text", () -> {
      if (!enabled && !granted("READ_SMS")) {
        requestPermissions(new String[]{"android.permission.READ_SMS"},14);
        toast("After granting access, tap Monitor new MMS text again.");
        return;
      }
      io.execute(() -> {
        try {
          MmsText.set(this,!enabled);
          runOnUiThread(() -> {
            if (dialog.isShowing()) { dialog.dismiss(); safe(this::smartPanel); }
          });
        } catch (Exception e) {
          runOnUiThread(() -> toast("Could not change MMS monitoring. Check SMS access."));
        }
      });
    });
    item(l, "Check latest MMS", () -> checkIntent(true,null));
    item(l, "Check latest SMS", () -> checkIntent(false,null));
  }

  void checkIntent(boolean mms, JSONArray sample) {
    if (sample == null && !granted("READ_SMS")) {
      requestPermissions(new String[]{"android.permission.READ_SMS"},14);
      toast("After granting access, run the check again.");
      return;
    }
    LinearLayout l = sheet();
    Dialog dialog = popup("Local AI check",l);
    String title = sample != null ? "Sample" : mms ? "Latest MMS text" : "Latest SMS";
    add(l,label(title + " · Read-only. No import, messages sent or read-status changes.",14,SOFT));
    TextView output = label("Checking on this phone…",16,AQUA);
    add(l,output);
    models.execute(() -> {
      String result;
      try {
        JSONArray row = sample == null ? MmsText.latest(this,mms) : sample;
        result = row == null ? "No readable text in the latest message." : Smart.preview(this,row);
      } catch (Exception e) {
        result = "Unable to check this message. Check SMS access and retry. (" + e.getClass().getSimpleName() + ")";
      }
      String report = result;
      runOnUiThread(() -> {
        if (dialog.isShowing() && !isDestroyed()) output.setText(report);
      });
    });
  }

  void filterSettings() throws Exception {
    LinearLayout l = sheet();
    Dialog d = popup("Filter settings", l);
    filterSwitch(l, "keywords", "Use my keywords", true);
    filterSwitch(l, "areas", "Use area rules for SMS and MMS", true);
    filterSwitch(l, "learning", "Use learned corrections", true);
    add(l, label("Automatic filtering", 16, AQUA));
    filterSwitch(l, "automatic", "Use built-in message checks", true);
    filterSwitch(l, "protect", "Protect codes, payments and reminders", true);
    filterSwitch(l, "recruiting", "Use recruiting and interview cues", true);
    item(l, "Smart filtering", this::smartPanel);
    filterSwitch(l, "junkOffers", "Send sales with opt-out wording to Junk", false);
    add(l, label("Opt-out wording alone keeps the normal result. Sales with opt-out wording go"
        + " to Promotion unless you switch on Junk. Protection applies to keywords, not an explicit"
        + " sender, phrase, pattern or area block.", 14, SOFT));
    add(l, label("Edit detection lists", 16, AQUA));
    add(l, label("Pause a list or edit its terms. Switching off built-in checks pauses all lists,"
        + " including automatic alert protection and sales detection.", 14, SOFT));
    JSONArray lists = (JSONArray) invoke("filter_lists");
    JSONObject opts = filters();
    JSONObject paused = opts.optJSONObject("paused");
    for (int i = 0; i < lists.length(); i++) {
      JSONObject group = lists.getJSONObject(i);
      boolean off = paused != null && paused.optBoolean(group.getString("key"));
      item(l, group.getString("title") + (off ? "   ·   Paused" : ""), () -> editList(group, d));
    }
    item(l, "Preview history", () -> preview(null));
  }

  void editList(JSONObject group, Dialog parent) throws Exception {
    String key = group.getString("key"), defaults = group.getString("terms");
    JSONObject opts = filters();
    JSONObject paused = opts.optJSONObject("paused"), terms = opts.optJSONObject("terms");
    LinearLayout l = sheet();
    Dialog d = popup(group.getString("title"), l);
    Switch active = new Switch(this);
    active.setText("Use this list");
    active.setTextColor(INK);
    active.setMinHeight(dp(48));
    active.setChecked(paused == null || !paused.optBoolean(key));
    add(l, active);
    add(l, label("One term per line. An empty list matches nothing. Save affects new messages.", 14, SOFT));
    EditText e = field("One term per line", terms == null ? defaults : terms.optString(key, defaults));
    e.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
    e.setMaxLines(10);
    e.setMinLines(4);
    e.setGravity(Gravity.TOP | Gravity.START);
    add(l, e);
    add(l, button("Save list", true, () -> {
      JSONObject updated = filters();
      JSONObject values = updated.optJSONObject("terms");
      JSONObject off = updated.optJSONObject("paused");
      if (values == null) values = j();
      if (off == null) off = j();
      values.put(key, e.getText().toString().trim());
      off.put(key, !active.isChecked());
      updated.put("terms", values).put("paused", off);
      p.edit().putString("filterOptions", updated.toString()).apply();
      d.dismiss();
      parent.dismiss();
      filterSettings();
    }));
    item(l, "Load original terms", () -> e.setText(defaults));
  }

  void rulesPage() throws Exception {
    LinearLayout row = box(true);
    weight(row, button("Add keyword", true, () -> editor(a("Keyword", "", 4))));
    weight(row, button("Area codes", false, this::areas));
    add(body, row);
    LinearLayout more = box(true);
    weight(more, button("Other rule", false, () -> editor(a("Phrase", "", 4))));
    weight(more, button("Filter settings", false, this::filterSettings));
    add(body, more);
    item(body, "Smart filtering", this::smartPanel);
    JSONArray rs = query("SELECT kind,value,category,id,enabled FROM rules WHERE kind!='Area' AND "
        + MESSAGE_RULES + " ORDER BY id DESC");
    ScrollView scroll = new ScrollView(this);
    LinearLayout list = box(false);
    scroll.addView(list);
    body.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
    JSONObject opts = filters();
    if (!opts.optBoolean("keywords", true))
      add(list, label("Keywords are paused in Filter settings.", 14, AQUA));
    if (rs.length() == 0) {
      add(list, label("No personal rules yet", 19, INK));
      add(list, label("Add a keyword or phrase for unwanted offers. For a broad topic, require"
          + " sales or opt-out wording. Trust a sender under Other rule.", 15, SOFT));
    }
    for (int i = 0; i < rs.length(); i++) {
      JSONArray rule = rs.getJSONArray(i);
      String type = rule.getString(0);
      ruleSwitch(list, rule.getLong(3), rule.getInt(4) == 1,
          rule.getString(1) + "\n" + (type.equals("Lead") ? "Sales keyword" : type)
              + "   ·   " + cats[rule.getInt(2)], () -> editor(rule));
    }
    item(body, "Preview and reclassify history", () -> preview(null));
  }

  void editor(JSONArray r) throws Exception {
    LinearLayout l = sheet();
    String[] kind = {r.getString(0)};
    boolean keyword = kind[0].equals("Keyword") || kind[0].equals("Lead");
    Dialog d = popup(keyword ? "Keyword" : "Rule", l);
    int[] cat = {r.getInt(2)};
    EditText e = field(keyword ? "Word or phrase" : "Sender, phrase or regex", r.getString(1));
    String[] kinds = {"Trust", "Sender", "Phrase", "Pattern", "Keyword", "Lead"};
    TextView type = button(kind[0], false, () -> {}),
        target = button(cats[cat[0]], false, () -> {});
    Switch context = new Switch(this);
    if (keyword) {
      add(l, label("Match whole words, ignoring capitalization and punctuation.", 14, SOFT));
      context.setText("Require sales or opt-out wording");
      context.setTextColor(INK);
      context.setMinHeight(dp(48));
      context.setChecked(kind[0].equals("Lead"));
    } else {
      type.setOnClickListener(v -> choose("Match by", kinds, i -> {
        kind[0] = kinds[i];
        type.setText(kind[0]);
        if (i == 0) {
          cat[0] = 0;
          target.setText(cats[0]);
        }
      }));
      add(l, type);
    }
    target.setOnClickListener(
        v -> {
          if (kind[0].equals("Trust")) toast("Trusted senders go to General");
          else
            choose(
                "Category",
                cats,
                i -> {
                  cat[0] = i;
                  target.setText(cats[i]);
                });
        });
    add(l, e);
    if (keyword) add(l, context);
    add(l, label("Send matching texts to", 14, AQUA));
    add(l, target);
    if (keyword) {
      add(l, label("For broad terms, require a sales cue or an opt-out line. You can edit both"
          + " lists in Filter settings. Avoid a standalone STOP rule if you want bank alerts.", 14, SOFT));
      JSONObject opts = filters();
      if (!opts.optBoolean("keywords", true)) add(l, label("All keywords are currently paused.", 14, AQUA));
    } else add(l, label("Patterns ignore capitalization. Sender rules take priority over text rules.", 14, SOFT));
    add(l, button("Preview matches", true, () -> {
      if (keyword) kind[0] = context.isChecked() ? "Lead" : "Keyword";
      JSONArray proposal = a(kind[0], e.getText().toString().trim(), cat[0]);
      invoke("validate", "rule", proposal);
      d.dismiss();
      preview(proposal, r.optLong(3, -1));
    }));
    if (r.length() > 3)
      item(
          l,
          "Remove this rule",
          () ->
              confirm(
                  "Remove rule",
                  r.getString(1) + "\nExisting messages stay in place until reclassified.",
                  () -> {
                    db.execSQL("DELETE FROM rules WHERE id=?", new Object[] {r.getLong(3)});
                    d.dismiss();
                    show();
                  }));
  }

  void preview(JSONArray r) {
    preview(r, -1);
  }

  void preview(JSONArray r, long original) {
    background(
        () -> {
          StringBuilder samples = new StringBuilder();
          int changed = bulk(false, r, samples, original);
          runOnUiThread(
              () -> {
                if (!active) return;
                LinearLayout l = sheet();
                Dialog d = popup("Review changes", l);
                if (r != null)
                  l.addView(
                      label(
                          r.optString(0) + "  →  " + cats[r.optInt(2)] + "\n" + r.optString(1),
                          17,
                          AQUA));
                l.addView(
                    label(
                        "Reapplying all rules would move "
                            + changed
                            + " messages across categories, including archived items."
                            + samples.toString(),
                        15,
                        INK));
                if (r != null)
                  item(
                      l,
                      "Save for future messages",
                      () -> {
                        saveRule(r, original, true);
                        d.dismiss();
                        show();
                      });
                add(
                    l,
                    button(
                        r == null ? "Reclassify history" : "Save and reclassify",
                        true,
                        () -> {
                          d.dismiss();
                          background(() -> bulk(true, r, null, original) + " category changes");
                        }));
              });
          return "Preview ready";
        });
  }

  String testSummary(JSONObject report, boolean compare) throws JSONException {
    int total = report.getInt("total");
    if (total == 0) return "No incoming SMS found. This test excludes MMS and RCS.";
    JSONArray counts = report.getJSONArray("counts"), opt = report.getJSONArray("optOut");
    int stops = 0;
    StringBuilder out = new StringBuilder("Tested ").append(total).append(" incoming SMS");
    for (int i = 0; i < cats.length; i++) {
      stops += opt.getInt(i);
      out.append(i % 2 == 0 ? "\n" : "    ").append(cats[i]).append(" ").append(counts.getInt(i));
    }
    out.append("\n\nOpt-out wording ").append(stops)
        .append("\nNotifications or transactions ").append(opt.getInt(2) + opt.getInt(3))
        .append("\nJunk with opt-out wording ").append(opt.getInt(4));
    if (compare) {
      out.append("\n\nKeyword matches ").append(report.getInt("matched"))
          .append(" · already Junk ").append(report.getInt("existingJunk"));
      if (report.getBoolean("keywordsEnabled")) {
        out.append("\nAdditional Junk with a keyword alone ").append(report.getInt("keywordJunk"))
            .append("\nWith sales or opt-out wording required ").append(report.getInt("leadJunk"));
      } else out.append("\nKeyword rules are paused.");
    }
    return out.toString();
  }

  void recentTest() {
    LinearLayout l = sheet();
    Dialog d = popup("Recent SMS", l);
    add(l, label("Rules only. Use Check latest SMS for an AI decision. Nothing gets imported or marked read.",
        14, SOFT));
    LinearLayout size = box(true);
    weight(size, label("Latest SMS (1–200)", 14, INK));
    EditText count = field("Count", "50"), terms = field("Optional keywords", "");
    count.setInputType(InputType.TYPE_CLASS_NUMBER);
    weight(size, count);
    add(l, size);
    add(l, terms);
    add(l, label("Separate words or phrases with commas. Compare two ways to filter them without saving rules.",
        14, SOFT));
    TextView result = label("", 15, AQUA);
    int[] generation = {0};
    TextWatcher reset = new TextWatcher() {
      public void beforeTextChanged(CharSequence t, int start, int count, int after) {}
      public void onTextChanged(CharSequence t, int start, int before, int count) {}
      public void afterTextChanged(Editable t) {
        generation[0]++;
        result.setText("");
      }
    };
    count.addTextChangedListener(reset);
    terms.addTextChangedListener(reset);
    add(l, button("Run local test", true, () -> {
      String input = count.getText().toString().trim();
      if (!input.matches("[0-9]{1,3}") || Integer.parseInt(input) < 1 || Integer.parseInt(input) > 200)
        throw new Exception("Choose 1–200 messages");
      int limit = Integer.parseInt(input);
      String words = terms.getText().toString().trim();
      if (!granted("READ_SMS")) {
        requestPermissions(new String[] {"android.permission.READ_SMS"}, 14);
        result.setText("After allowing SMS access, tap Run local test again.");
        return;
      }
      int request = ++generation[0];
      result.setText("Checking on this phone…");
      io.execute(() -> {
        String status;
        try {
          status = testSummary(testRecent(this, limit, words), !words.isEmpty());
        } catch (IllegalArgumentException e) {
          status = "Check the keywords and try again. Each phrase must include a letter or number.";
        } catch (Exception e) {
          status = "Couldn’t read the SMS inbox. Check SMS access and try again.";
        }
        String output = status;
        runOnUiThread(() -> {
          if (d.isShowing() && request == generation[0]) result.setText(output);
        });
      });
    }));
    add(l, result);
  }

  void test() throws Exception {
    LinearLayout l = sheet();
    EditText sender = field("Sender", ""), message = field("Message to test", "");
    TextView answer = label("", 16, AQUA);
    add(l, label("Try your current rules. Samples stay out of your inbox.", 14, SOFT));
    LinearLayout latest = box(true);
    weight(latest, button("Check latest SMS", false, () -> checkIntent(false, null)));
    weight(latest, button("Check latest MMS", false, () -> checkIntent(true, null)));
    add(l, latest);
    item(l, "Background & models", this::reviewPanel);
    item(l, "Test recent SMS", this::recentTest);
    JSONArray samples = (JSONArray) invoke("samples");
    LinearLayout row = null;
    for (int i = 0; i < samples.length(); i++) {
      if (i % 2 == 0) {
        row = box(true);
        add(l, row);
      }
      JSONObject sample = samples.getJSONObject(i);
      weight(row, button(sample.getString("title"), false, () -> {
        sender.setText(sample.getString("sender"));
        message.setText(sample.getString("body"));
        showTest(answer, sample.getJSONObject("sms"));
      }));
    }
    TextWatcher reset = new TextWatcher() {
      public void beforeTextChanged(CharSequence t, int start, int count, int after) {}
      public void onTextChanged(CharSequence t, int start, int before, int count) {}
      public void afterTextChanged(Editable t) { answer.setText(""); }
    };
    sender.addTextChangedListener(reset);
    message.addTextChangedListener(reset);
    add(l, sender);
    add(l, message);
    LinearLayout run = box(true);
    weight(run, button("Run rules", false, () -> {
      String number = sender.getText().toString().trim(), body = message.getText().toString();
      if (body.trim().isEmpty()) throw new Exception("Enter a message to test");
      showTest(answer, (JSONObject) invoke("classify", "message", a(number, body)));
    }));
    weight(run, button("Check with local AI", true, () -> {
      if (message.getText().toString().trim().isEmpty()) throw new Exception("Choose a sample or enter text");
      checkIntent(false, a(sender.getText().toString(), message.getText().toString()));
    }));
    add(l, run);
    add(l, answer);
    item(l, "Ask about this sample", () -> {
      if (message.getText().toString().trim().isEmpty()) throw new Exception("Enter a sample message");
      help(a(sender.getText().toString(), message.getText().toString()));
    });
    popup("Filter test", l);
  }

  void showTest(TextView answer, JSONObject sms) throws Exception {
    answer.setText("Rules · " + sms.getString("name") + "\n" + sms.getString("reason"));
  }

  void stats() throws Exception {
    Calendar today = Calendar.getInstance();
    today.set(Calendar.HOUR_OF_DAY, 0);
    today.set(Calendar.MINUTE, 0);
    today.set(Calendar.SECOND, 0);
    today.set(Calendar.MILLISECOND, 0);
    JSONArray rec =
        query(
                "SELECT count(*),coalesce(sum(stamp>=?),0),coalesce(sum(category=4),0) FROM"
                    + " messages",
                "" + today.getTimeInMillis())
            .getJSONArray(0);
    int total = rec.getInt(0);
    LinearLayout metrics = box(true);
    metrics.setBackground(surface(CARD, 16));
    for (int i = 0; i < 3; i++) {
      TextView t =
          label(
              rec.getInt(i) + "\n" + new String[] {"Total", "Today", "Junk"}[i],
              17,
              i == 2 ? AQUA : INK);
      t.setGravity(Gravity.CENTER);
      weight(metrics, t);
    }
    add(body, metrics);
    int[] counts = new int[5];
    JSONArray countsBy = query("SELECT category,count(*) FROM messages GROUP BY category");
    for (int i = 0; i < countsBy.length(); i++) {
      JSONArray m = countsBy.getJSONArray(i);
      counts[m.getInt(0)] = m.getInt(1);
    }
    for (int i = 0; i < 5; i++) {
      LinearLayout line = box(false);
      line.addView(
          label(
              cats[i]
                  + "     "
                  + counts[i]
                  + "    ·    "
                  + (total == 0
                      ? "—"
                      : String.format(Locale.US, "%.1f%%", 100.0 * counts[i] / total)),
              15,
              tint[i]));
      ProgressBar progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
      progress.setMax(Math.max(total, 1));
      progress.setProgress(counts[i]);
      progress.setProgressTintList(android.content.res.ColorStateList.valueOf(tint[i]));
      line.addView(progress, new LinearLayout.LayoutParams(-1, dp(7)));
      body.addView(line, new LinearLayout.LayoutParams(-1, 0, 1));
    }
    add(body, button("Missed junk reported    " + p.getInt("misses", 0), false, () -> help(null)));
  }

  boolean granted(String permission) {
    return checkSelfPermission("android.permission." + permission) == 0;
  }

  boolean listening() {
    return getSystemService(NotificationManager.class)
        .isNotificationListenerAccessGranted(new ComponentName(this, Chats.class));
  }

  void setup() {
    LinearLayout l = sheet();
    Dialog d = popup("Message access", l);
    l.addView(
        label(
            "Filter messages locally. Test examples without granting access. Add keywords and"
                + " area codes in Rules. No area codes are blocked by default.",
            15,
            SOFT));
    add(l, button("Try sample messages", true, this::test));
    item(
        l,
        granted("RECEIVE_SMS") ? "Incoming SMS enabled" : "Enable incoming SMS",
        () -> {
          d.dismiss();
          requestPermissions(new String[] {"android.permission.RECEIVE_SMS"}, 11);
        });
    item(
        l,
        "Notification permission & channels",
        () -> {
          d.dismiss();
          if (Build.VERSION.SDK_INT >= 33 && !granted("POST_NOTIFICATIONS"))
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 12);
          else
            startActivity(
                new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName()));
        });
    item(l, "Area codes", this::areas);
    item(l, "Smart filtering", this::smartPanel);
    item(l, "History & backup", this::data);
    item(l, "Chat apps & duplicate alerts", this::chats);
    item(l, "Models", this::modelsPanel);
    item(l, "Ask for setup help", () -> help(null));
  }

  void settings() {
    LinearLayout l = sheet();
    popup("Settings", l);
    toggle(l, "attack", "Under attack", false);
    toggle(l, "archive", "Auto-archive new junk", false);
    toggle(l, "localJunk", "Keep new junk only in Spam Denied", false);
    l.addView(
        label(
            "Requires the default SMS role. Held texts stay recoverable here. Back them up before"
                + " uninstalling.",
            13,
            SOFT));
    item(l, "Area codes", this::areas);
    item(l, "Filter settings", this::filterSettings);
    item(l, "Background & models", this::reviewPanel);
    item(l, "Smart filtering", this::smartPanel);
    item(l, "Message access", this::setup);
    item(l, "Default SMS app", this::smsRole);
    item(l, "Chat apps & duplicate alerts", this::chats);
    item(
        l,
        "Alert categories",
        () -> {
          LinearLayout alerts = sheet();
          for (int i = 0; i < 5; i++) toggle(alerts, "alert" + i, cats[i], i != 4 && i != 1);
          popup("SMS alerts", alerts);
        });
    item(l, "Models", this::modelsPanel);
    item(l, "Data & history", this::data);
    item(l, "Diagnostics", this::diagnostics);
  }

  void chats() {
    LinearLayout l = sheet();
    popup("Notification access", l);
    l.addView(
        label(
            "Android grants broad access. Only selected apps’ message notifications enter your Hub."
                + " Dismissal occurs after posting and may not prevent a sound.",
            14,
            SOFT));
    item(
        l,
        listening() ? "Manage listener access" : "Grant notification access",
        () -> startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)));
    toggle(l, "dismiss", "Dismiss all default SMS alerts", false);
    toggle(l, "mute", "Dismiss suspected junk alerts", false);
    toggle(l, "hub", "Hub · include chat notifications", false);
    item(
        l,
        "Select chat apps",
        () -> {
          LinearLayout apps = sheet();
          popup("Chat sources", apps);
          PackageManager pm = getPackageManager();
          Set<String> seen = new HashSet<>();
          List<ResolveInfo> choices =
              pm.queryIntentActivities(
                  new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0);
          choices.sort(new ResolveInfo.DisplayNameComparator(pm));
          for (ResolveInfo r : choices) {
            String id = r.activityInfo.packageName;
            if (!seen.add(id)
                || id.equals(getPackageName())
                || id.equals(Telephony.Sms.getDefaultSmsPackage(this))) continue;
            toggle(apps, "app:" + id, r.loadLabel(pm).toString(), false);
          }
        });
  }

  void data() {
    LinearLayout l = sheet();
    Dialog dataWindow = popup("Data & history", l);
    item(l, "Test recent SMS", this::recentTest);
    item(
        l,
        "Import SMS inbox",
        () -> {
          if (!granted("READ_SMS"))
            requestPermissions(new String[] {"android.permission.READ_SMS"}, 13);
          else background(() -> history(this) + " messages added");
        });
    item(l, "Reclassify history", () -> preview(null));
    item(
        l,
        "Archive",
        () -> {
          dataWindow.dismiss();
          nav("Archive");
        });
    l.addView(
        label(
            "CSV and configuration exports are readable. Encrypted backups include messages, rules"
                + " and preferences. Keys stay on this device.",
            14,
            SOFT));
    item(l, "Export CSV", () -> document(1));
    item(l, "Encrypted backup", () -> password(2));
    item(l, "Merge backup", () -> password(4));
    item(l, "Export configuration", () -> document(3));
  }

  void password(int kind) {
    LinearLayout l = sheet();
    Dialog d = popup("Backup password", l);
    EditText pass = field("Password", "");
    pass.setInputType(129);
    add(l, pass);
    item(
        l,
        kind == 4 ? "Merge messages, rules & settings" : "Choose destination",
        () -> {
          if (pass.length() == 0) throw new Exception("Enter a password");
          pw = pass.getText().toString();
          d.dismiss();
          document(kind);
        });
  }

  void document(int kind) {
    Intent pick =
        new Intent(kind == 4 ? Intent.ACTION_OPEN_DOCUMENT : Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(
                kind == 1
                    ? "text/csv"
                    : kind == 3
                        ? "application/json"
                        : kind == 4 ? "*/*" : "application/octet-stream");
    if (kind != 4)
      pick.putExtra(
          Intent.EXTRA_TITLE,
          "Spam-Denied__"
              + (kind == 1 ? "Messages" : kind == 2 ? "Backup" : "Configuration")
              + "__"
              + new java.text.SimpleDateFormat("yyyy-MM-dd__HH-mm-ssZ", Locale.US)
                  .format(new Date())
              + (kind == 1 ? ".csv" : kind == 2 ? ".mfb" : ".json"));
    startActivityForResult(pick, kind);
  }

  public void onActivityResult(int k, int result, Intent data) {
    super.onActivityResult(k, result, data);
    if (k == 21) {
      show();
      return;
    }
    String password = pw;
    pw = "";
    if (result != RESULT_OK || data == null) return;
    Uri uri = data.getData();
    background(
        () -> {
          if ((k == 2 || k == 4) && password.isEmpty())
            throw new Exception("Re-enter the backup password");
          if (k == 4) return Files.restore(this, uri, password) + " messages restored";
          Files.write(this, uri, k, password);
          return "Export saved";
        });
  }

  public void onRequestPermissionsResult(int code, String[] names, int[] results) {
    super.onRequestPermissionsResult(code, names, results);
    if (results.length > 0 && results[0] == 0) {
      if (code == 13) background(() -> history(this) + " messages added");
      else show();
    } else
      confirm(
          "Permission unavailable",
          "Open app permissions to enable this feature. Other tools remain available.",
          () ->
              startActivity(
                  new Intent(
                      Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                      Uri.parse("package:" + getPackageName()))));
  }

  void diagnostics() {
    LinearLayout l = sheet();
    Dialog d = popup("Live configuration", l);
    TextView info = label("", 15, INK);
    add(l, info);
    Runnable update =
        new Runnable() {
          public void run() {
            if (!d.isShowing()) return;
            info.setText(
                "Message filtering  ·  "
                    + (Smart.allowed("smart") ? "Local model" : "Local rules")
                    + "\nAICore intent review    " + Smart.allowed("deviceIntent")
                    + "\nMMS text monitoring    " + MmsText.enabled(Panel.this)
                    + "\n"
                    + p.getAll().size()
                    + " settings  ·  "
                    + rules().length()
                    + " rules\n"
                    + Runtime.getRuntime().availableProcessors()
                    + " CPU threads  ·  "
                    + Build.SUPPORTED_ABIS[0]
                    + "\nSMS permission    "
                    + granted("RECEIVE_SMS")
                    + "\nHistory access    "
                    + granted("READ_SMS")
                    + "\nNotification listener    "
                    + listening()
                    + "\nAlerts    "
                    + getSystemService(NotificationManager.class).areNotificationsEnabled()
                    + "\nDevice    "
                    + (get("device").isEmpty() ? "Unchecked" : get("device"))
                    + "\nLast issue    "
                    + (get("last").isEmpty() ? "None recorded" : get("last")));
            info.postDelayed(this, 1200);
          }
        };
    update.run();
    item(l, "Apply rules to history", () -> preview(null));
    item(l, "Export configuration", () -> document(3));
  }

  void modelsPanel() {
    LinearLayout l = sheet();
    Dialog panel = popup("Models", l);
    l.addView(label("On this phone  ·  AICore", 16, AQUA));
    TextView state =
        label(
            get("device").isEmpty() ? "The system selects the available model." : get("device"),
            15,
            SOFT);
    add(l, state);
    for (boolean download : new boolean[] {false, true})
      item(
          l,
          download ? "Download if available" : "Check device model",
          () -> {
            state.setText("Checking…");
            Core.models.execute(
                () -> {
                  try {
                    String result = Models.check(this, download);
                    p.edit().putString("device", result).apply();
                    runOnUiThread(() -> state.setText(result));
                  } catch (Throwable e) {
                    String failure = Models.describe(e);
                    p.edit().putString("device", failure).apply();
                    runOnUiThread(() -> state.setText(failure));
                  }
                });
          });
    item(l, "Background & models", this::reviewPanel);
    item(l, "Smart filtering", this::smartPanel);
    toggle(l, "auto", "Explain message when opened", false);
    l.addView(label("How to answer questions", 16, AQUA));
    String[] labels = {"Device first", "Second opinion", "Local only"};
    String[] modes = {"first", "together", "local"};
    String[] details = {
      "Try AICore first. If unavailable, offer your selected model or give offline guidance.",
      "Ask AICore, then preview a second review with the local answer included.",
      "Use AICore and the offline guide. No provider requests."
    };
    int mode = Math.max(0, Arrays.asList(modes).indexOf(get("mode")));
    item(l, labels[mode] + "   ▾", () -> choose("Review mode", labels, index -> {
      p.edit().putString("mode", modes[index]).apply();
      if (index==2) clearRoute();
      panel.dismiss();
      modelsPanel();
    }));
    l.addView(label(details[mode], 14, SOFT));
    l.addView(label("Optional providers", 16, AQUA));
    l.addView(label("Keys use Android Keystore. Assistant requests show a preview."
        + " Background & models separately controls automatic review.", 14, SOFT));
    for (String id : Models.PROVIDERS) {
      boolean active = Models.configured(id);
      item(l, id + "  ·  " + (active ? get("model" + id) : "Set up")
          + (active && id.equals(get("preferred")) ? "  ✓" : ""), () -> {
            panel.dismiss();
            provider(id);
          });
    }
  }

  void provider(String id) {
    LinearLayout l = sheet();
    boolean server = id.equals("Server");
    Dialog d = popup(server ? "Model server" : id, l);
    EditText url=field("Chat endpoint",get("serverUrl"));
    if (server) {
      add(l,label("OpenAI-compatible endpoint or Ollama /api/chat. A stable alias follows model changes on the server.",14,SOFT));
      url.setSingleLine(true);
      url.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
      add(l,url);
    }
    EditText model = field("Exact model ID", get("model" + id)),
        key = field(get("key" + id).isEmpty() ? "API key" : "Stored key · leave blank to keep", "");
    key.setSingleLine(true);
    key.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
    key.setTransformationMethod(android.text.method.PasswordTransformationMethod.getInstance());
    key.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
    key.setSaveEnabled(false);
    key.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
    model.setSingleLine(true);
    model.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
    add(l, model);
    add(l, key);
    Switch api = new Switch(this);
    if (id.equals("OpenAI")) {
      api.setText("Use Responses API");
      api.setTextColor(INK);
      api.setMinHeight(dp(48));
      api.setChecked(p.getBoolean("responses", get("modelOpenAI").isEmpty()));
      add(l, api);
      l.addView(label("Turn off for Chat Completions models.", 14, SOFT));
    }
    item(l, "Save as preferred model", () -> {
      String m = model.getText().toString().trim();
      if (m.isEmpty()) throw new Exception("Enter the model ID");
      String k = key.getText().toString().trim();
      String address=server ? Models.endpoint(url.getText().toString()) : "";
      if (server && !address.equals(get("serverUrl")) && k.isEmpty() && !get("key"+id).isEmpty())
        throw new Exception("Enter the key for the new endpoint or forget the previous connection");
      if (!server && k.isEmpty() && get("key"+id).isEmpty()) throw new Exception("Enter an API key");
      synchronized (Models.connections) {
        if (!k.isEmpty()) Models.save(id, k);
        SharedPreferences.Editor edit=p.edit().putString("model"+id,m).putString("preferred",id);
        if (server) edit.putString("serverUrl",address);
        if (id.equals("OpenAI")) edit.putBoolean("responses",api.isChecked());
        edit.apply();
        if (!Models.connection().equals(get("autoConnection"))) clearRoute();
      }
      key.setText("");
      d.dismiss();
      modelsPanel();
    });
    if (Models.configured(id))
      item(l, "Forget provider", () -> confirm("Forget provider", "Remove the saved " + id + " model and key?", () -> {
        synchronized (Models.connections) {
          SharedPreferences.Editor edit=p.edit().remove("key"+id).remove("model"+id);
          if(server) edit.remove("serverUrl");
          if (id.equals(get("preferred"))) {edit.remove("preferred");clearRoute();}
          edit.apply();
        }
        d.dismiss();
        modelsPanel();
      }));
  }

  void help(JSONArray m) {
    LinearLayout l = sheet();
    Dialog d = popup(m == null ? "Setup & advice" : "Message review", l);
    String bodyText = m == null ? "" : m.optString(1);
    if (m != null) l.addView(label(bodyText, 14, SOFT));
    EditText question =
        field(
            "What would you like to change?",
            m == null ? "" : "Is this spam? Explain and suggest a narrow rule.");
    add(l, question);
    TextView reply = label("", 16, INK);
    reply.setBackground(surface(CARD, 16));
    reply.setPadding(dp(14), dp(12), dp(14), dp(12));
    reply.setVisibility(View.GONE);
    reply.addTextChangedListener(new TextWatcher() {
      public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
      public void onTextChanged(CharSequence s, int start, int before, int count) {}
      public void afterTextChanged(Editable s) { reply.setVisibility(s.length() == 0 ? View.GONE : View.VISIBLE); }
    });
    reply.setTextIsSelectable(true);
    LinearLayout actions = box(false);
    Review review = new Review(d, m, reply, actions);
    LinearLayout options = box(true);
    weight(options, button("Guide", false, () -> review.guide(question.getText().toString())));
    weight(options, button("Ask", true, () -> review.start(question.getText().toString(), false)));
    TextView route = label("", 14, SOFT);
    add(l, route);
    add(l, options);
    add(l, reply);
    add(l, actions);
    LinearLayout providers = box(false);
    add(l, providers);
    Runnable refreshModels = () -> {
      providers.removeAllViews();
      boolean local = get("mode").equals("local");
      route.setText(local ? "Local only · AICore or offline guide"
          : get("mode").equals("together") ? "AICore first · preview a second opinion"
          : "AICore first · provider fallback with preview");
      if (!local) for (String id : Models.PROVIDERS) {
        if (Models.configured(id))
          item(providers, "Preview with " + id, () -> review.preview(id, question.getText().toString(), review.prior));
      }
    };
    refreshModels.run();
    d.getWindow().getDecorView().getViewTreeObserver().addOnWindowFocusChangeListener(
        focused -> { if (focused && d.isShowing()) refreshModels.run(); });
    item(l, "Models & privacy", this::modelsPanel);
    question.addTextChangedListener(new TextWatcher() {
      public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
      public void onTextChanged(CharSequence s, int start, int before, int count) {}
      public void afterTextChanged(Editable s) { review.reset(); }
    });
    if (m == null) {
      reply.setText(
          "Setup now\n"
              + (granted("RECEIVE_SMS")
                  ? "Incoming SMS enabled"
                  : "Enable incoming SMS under Message access")
              + "\n"
              + (getSystemService(NotificationManager.class).areNotificationsEnabled()
                  ? "Alerts enabled"
                  : "Allow notifications to see new alerts")
              + "\n"
              + "Manage keywords and area codes in Rules"
              + "\n"
              + p.getInt("misses", 0)
              + " missed junk reports");
      item(l, "Message access", this::setup);
      item(l, "Area codes", this::areas);
    }
    item(
        l,
        "Save feature idea",
        () -> {
          String note = question.getText().toString() + "\n" + reply.getText();
          if (note.trim().isEmpty()) throw new Exception("Enter an idea");
          p.edit().putString("ideas", note + "\n\n" + get("ideas")).apply();
          toast("Saved locally");
        });
    item(
        l,
        "Saved ideas",
        () -> text("Ideas", get("ideas").isEmpty() ? "No saved ideas" : get("ideas")));
  }

  final class Review {
    final Dialog dialog;
    final JSONArray message;
    final TextView result;
    final LinearLayout buttons;
    int seq;
    String prior = "";

    Review(Dialog d, JSONArray m, TextView text, LinearLayout actions) {
      dialog = d;
      message = m;
      result = text;
      buttons = actions;
    }

    void reset() {
      seq++;
      prior = "";
      buttons.removeAllViews();
      result.setText("");
    }

    boolean current(int task) {
      return seq == task && dialog.isShowing() && !isDestroyed();
    }

    JSONObject route(String event, String q, boolean automatic) throws Exception {
      return (JSONObject) invoke("review", "mode", get("mode"), "event", event,
          "automatic", automatic, "question", q, "answer", prior, "preferred", get("preferred"),
          "configured", j("OpenAI", Models.configured("OpenAI"), "Anthropic", Models.configured("Anthropic"), "Server", Models.configured("Server")));
    }

    String prompt(String q, String previous) throws Exception {
      return (String) invoke("prompt", "question", q,
          "body", message == null ? "" : message.getString(1), "prior", previous);
    }

    void guide(String q) throws Exception {
      reset();
      result.setText((String) invoke("help", "question", q));
      offlineMessage();
    }

    void offlineMessage() throws Exception {
      if (message == null) return;
      JSONObject verdict = (JSONObject) invoke("classify", "message", message);
      result.append("\n\nOn this phone · " + verdict.getString("name") + "\n" + verdict.getString("reason"));
      item(buttons, "Suggest a local rule", () -> suggestFromHistory());
    }

    void suggestFromHistory() throws Exception {
      JSONArray proposal = (JSONArray) invoke("suggest", "message", message,
          "rows", query("SELECT sender,body,category FROM messages ORDER BY stamp DESC LIMIT 500"));
      editor(proposal);
    }

    void start(String question, boolean automatic) throws Exception {
      String q = question.trim();
      if (q.isEmpty()) throw new Exception("Enter a question");
      reset();
      if (!route("start", q, automatic).getString("step").equals("device")) return;
      int task = seq;
      String input = prompt(q, "");
      result.setText("AICore · checking on this phone…");
      Core.models.execute(() -> {
        try {
          String answer = Models.local(Panel.this, input);
          runOnUiThread(() -> {
            if (!current(task)) return;
            showAnswer("AICore", answer);
            safe(() -> next("success", q, automatic));
          });
        } catch (Throwable failure) {
          runOnUiThread(() -> {
            if (!current(task)) return;
            result.setText("AICore unavailable · " + failure.getClass().getSimpleName());
            safe(() -> next("unavailable", q, automatic));
          });
        }
      });
    }

    void next(String event, String q, boolean automatic) throws Exception {
      JSONObject action = route(event, q, automatic);
      if (event.equals("unavailable")) {
        if (!automatic) result.append("\n\nOffline guide\n" + (action.has("text")
            ? action.getString("text") : invoke("help", "question", q)));
        offlineMessage();
      }
      if (action.getString("step").equals("preview")) {
        String id = action.getString("provider");
        if (active) preview(id, q, action.getString("prior"));
        else item(buttons, "Preview with " + id, () -> preview(id, q, action.getString("prior")));
      }
    }

    void preview(String id, String q, String previous) throws Exception {
      if (get("mode").equals("local")) throw new Exception("Local only is selected in Models");
      if (q.trim().isEmpty()) throw new Exception("Enter a question");
      if (!Models.configured(id)) { provider(id); return; }
      final String model = get("model" + id);
      final String destination=get("serverUrl");
      final boolean responses = on("responses");
      final String input = prompt(q, previous);
      final int task = seq;
      LinearLayout l = sheet();
      Dialog preview = popup("Review before sending", l);
      add(l, label(id + "  ·  " + model + (id.equals("Server")?"\n"+destination:""), 16, AQUA));
      add(l, label(input, 14, INK));
      add(l, button("Send to " + id, true, () -> {
        if (!current(task) || get("mode").equals("local") || !model.equals(get("model" + id)) || (id.equals("Server") && !destination.equals(get("serverUrl")))) {
          preview.dismiss();
          throw new Exception("Review changed. Preview it again.");
        }
        preview.dismiss();
        int remote = ++seq;
        String before = result.getText().toString();
        result.setText(id + " · reviewing…");
        Core.models.execute(() -> {
          try {
            String answer = Models.cloud(id, model, responses, input);
            runOnUiThread(() -> {
              if (!current(remote)) return;
              showAnswer(id + " · " + model, answer);
              if (!previous.isEmpty()) result.append("\n\nPrevious answer\n" + previous);
            });
          } catch (Exception error) {
            runOnUiThread(() -> {
              if (current(remote)) result.setText(before + "\n\n" + id + " unavailable · "
                  + (error instanceof java.io.IOException ? error.getMessage() : error.getClass().getSimpleName()));
            });
          }
        });
      }));
      item(l, "Keep on this phone", preview::dismiss);
    }

    void showAnswer(String name, String answer) {
      prior = answer;
      result.setText(name + "\n" + answer);
      buttons.removeAllViews();
      if (message == null) return;
      try {
        JSONObject local = (JSONObject) invoke("classify", "message", message);
        String verdict = local.optString("contentCategory", local.getString("name"));
        result.append("\n\nLocal filter · " + local.getString("name") + "\n" + local.getString("reason"));
        JSONArray rule = (JSONArray) invoke("proposal", "message", message, "answer", answer,
            "verdict", verdict);
        item(buttons, "Review " + cats[rule.getInt(2)] + " rule", () -> editor(rule));
      } catch (Exception e) {
        result.append("\n" + (e instanceof IllegalArgumentException ? e.getMessage() : "Review the rule manually."));
        item(buttons, "Suggest a local rule", () -> suggestFromHistory());
        item(buttons, "Create a rule manually", () -> editor(a("Phrase", "", 4)));
      }
    }
  }
}
