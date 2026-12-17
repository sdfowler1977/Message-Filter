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
  LinearLayout root;
  String pw="";
  boolean active;
  JSONObject state=j();
  private native String dispatch(String packet);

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

  LinearLayout sheet() {
    LinearLayout l = box(false);
    l.setPadding(dp(16), dp(15), dp(16), dp(16));
    l.setBackground(surface(BG, 18));
    return l;
  }

  Dialog popup(String name, LinearLayout l) {
    Dialog d = new Dialog(this);
    privacy(d.getWindow());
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


  // A native dialog owns only its widget handles and Android lifecycle.
  final class Frame {
    Dialog dialog;
    int generation;
    final Map<String, View> widgets=new HashMap<>();
    final JSONObject form=j();
    JSONObject values() throws Exception {
      JSONObject v=new JSONObject(form.toString());
      for (Map.Entry<String,View> e : widgets.entrySet()) {
        View control=e.getValue();
        if (control instanceof EditText) v.put(e.getKey(),((EditText)control).getText().toString());
        if (control instanceof Switch) v.put(e.getKey(),((Switch)control).isChecked());
      }
      return v;
    }
    void patch(String id,Object value) throws Exception {
      View v=widgets.get(id);
      if (v instanceof LinearLayout) {
        LinearLayout l=(LinearLayout)v;
        l.removeAllViews();
        render(this,l,(JSONArray)value);
      } else if (v instanceof TextView) ((TextView)v).setText(String.valueOf(value));
      else form.put(id,value);
    }
    void changed() {
      generation++;
      form.remove("_answer");
      View v=widgets.get("output");
      if (v instanceof LinearLayout) ((LinearLayout)v).removeAllViews();
    }
  }
  Frame home=new Frame();
  final ArrayList<Frame> stack=new ArrayList<>();
  Frame top(){return stack.isEmpty()?home:stack.get(stack.size()-1);}
  void event(Frame f,JSONArray act) throws Exception {
    JSONObject packet=j("action",act,"state",state,"fields",f.values(),"prefs",Platform.snapshot(this));
    apply(f,new JSONObject(dispatch(packet.toString())),true);
  }

  void task(Frame f,JSONArray act) throws Exception {
    int request=++f.generation;
    String input=j("action",act,"state",state,"fields",f.values(),"prefs",Platform.snapshot(this)).toString();
    LinearLayout output=(LinearLayout)f.widgets.get("output");
    if(output!=null){output.removeAllViews();add(output,label("Checking…",15,AQUA));}
    else toast("Working…");
    models.execute(()->{
      try {
        JSONObject reply=new JSONObject(dispatch(input));
        runOnUiThread(()->safe(()->{
          if(isDestroyed()||request!=f.generation||(f.dialog!=null&&!f.dialog.isShowing()))return;
          if(reply.has("error")&&output!=null)output.removeAllViews();
          apply(f,reply,false);
        }));
      }catch(Exception e){runOnUiThread(()->toast("Could not finish the request"));}
    });
  }

  private String platform(String request) {
    try {return j("value",Platform.call(this,new JSONArray(request))).toString();}
    catch(Exception e) {
      String msg=e.getMessage();
      return j("error",msg!=null&&msg.length()<200?msg:e.getClass().getSimpleName()).toString();
    }
  }

  void apply(Frame f,JSONObject reply,boolean update) throws Exception {
    if(reply.has("error"))throw new Exception(reply.getString("error"));
    if(update)state=reply.getJSONObject("state");
    JSONArray effects=reply.getJSONArray("effects");
    for(int i=0;i<effects.length();i++){
      JSONArray e=effects.getJSONArray(i);
      switch(e.getString(0)){
        case "screen": draw(e);break;
        case "popup":{
          f=new Frame();
          LinearLayout l=sheet();render(f,l,e.getJSONArray(2));
          Frame added=f;
          f.dialog=popup(e.getString(1),l);
          stack.add(f);
          f.dialog.setOnDismissListener(d-> {stack.remove(added);added.generation++;});
          break;
        }
        case "close":{
          for(int k=e.getInt(1);k>0&&!stack.isEmpty();--k)
            stack.remove(stack.size()-1).dialog.dismiss();
          f=top();break;
        }
        case "set":f.patch(e.getString(1),e.get(2));break;
        case "refresh":show();break;
        case "dispatch":event(f,e.getJSONArray(1));break;
        case "task":task(f,e.getJSONArray(1));break;
        case "toast":toast(e.getString(1));break;
        case "toEnd":scrolls.remove(viewKey());scrollKey=null;break;
        case "exit":super.onBackPressed();break;
        default:throw new Exception("Unknown view operation");
      }
    }
  }
  void show(){if(root!=null&&!isDestroyed()) safe(()->event(home,a("main")));}
  // Screenshots and screen recording are allowed unless the user turns on the privacy option.
  static void privacy(Window w){
    if(on("privacyScreen"))w.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    else w.clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
  }
  // Scroll positions per list or conversation, so returning to a view lands where the user left it.
  final HashMap<String,Integer> scrolls=new HashMap<>();
  ScrollView scroller;View scrolled;String scrollKey;boolean bottomAnchored;
  JSONArray moreAction;boolean moreAtTop,loadingMore,placed;
  String viewKey(){
    return state.optString("page")+"|"+state.optString("filter")+"|"+state.optString("search")+"|"+state.optString("thread");
  }
  void remember(){
    // A redraw before the last view was placed would save its unscrolled top as the user's position.
    if(scroller==null||scrollKey==null||!placed)return;
    int y=scroller.getScrollY();
    scrolls.put(scrollKey,bottomAnchored?scrolled.getHeight()-y:y);
  }
  void draw(JSONArray e)throws Exception {
    Frame next=new Frame();
    LinearLayout header=box(true),contents=box(false);
    JSONArray h=e.getJSONArray(1),icons=h.getJSONArray(2);
    for(int i=0;i<icons.length();i++){
      if(i==1)weight(header,single(h.getString(1),21,INK,true));
      JSONArray icon=icons.getJSONArray(i);
      header.addView(iconButton(icon.getString(0),icon.getString(1),()->event(next,icon.getJSONArray(2))));
    }
    remember();
    // Lists keep their place; a conversation reopens at its newest message.
    if(scrollKey!=null&&!scrollKey.endsWith("|")&&!scrollKey.equals(viewKey()))scrolls.remove(scrollKey);
    moreAction=null;loadingMore=false;
    privacy(getWindow());
    render(next,contents,e.getJSONArray(2));
    ScrollView sc=new ScrollView(this);sc.addView(contents);sc.setFillViewport(true);
    String key=viewKey();boolean thread=!state.optString("thread").isEmpty();
    Integer saved=scrolls.get(key);
    scroller=sc;scrolled=contents;scrollKey=key;bottomAnchored=thread;placed=false;
    sc.post(()->{
      if(saved!=null)sc.scrollTo(0,thread?contents.getHeight()-saved:saved);
      else if(thread)sc.scrollTo(0,contents.getHeight());
      if(sc==scroller)placed=true;
      sc.setOnScrollChangeListener((v,x,y,ox,oy)->{
        if(moreAction==null||loadingMore||sc!=scroller)return;
        boolean edge=moreAtTop?y<dp(240):y+sc.getHeight()>=contents.getHeight()-dp(600);
        if(edge){loadingMore=true;safe(()->event(home,moreAction));}
      });
    });
    View tabs=node(next,e.getJSONArray(3)),bottom=node(next,e.getJSONArray(4));
    home=next;
    root.removeAllViews();add(root,header);divider(root);
    root.addView(sc,new LinearLayout.LayoutParams(-1,0,1));
    divider(root);add(root,tabs);add(root,bottom);
  }

  TextView single(String text,int size,int color,boolean bold){
    TextView v=label(text,size,color);
    v.setSingleLine();v.setEllipsize(TextUtils.TruncateAt.END);
    if(bold)v.setTypeface(Typeface.DEFAULT_BOLD);
    return v;
  }

  void render(Frame f,LinearLayout parent,JSONArray children)throws Exception{
    for(int i=0;i<children.length();i++)add(parent,node(f,children.getJSONArray(i)));
  }
  void style(View v,boolean selected){
    ((TextView)v).setTextColor(selected?BG:INK);
    v.setBackground(surface(selected?AQUA:CARD,22));
    v.setSelected(selected);
  }
  View node(Frame f,JSONArray n)throws Exception {
    String type=n.getString(0),name=n.optString(1);
    switch(type){
      case "text":{
        String color=n.getString(3);
        TextView t=label(name,n.getInt(2),color.equals("accent")?AQUA:color.equals("soft")?SOFT:INK);
        if(color.equals("select"))t.setTextIsSelectable(true);
        return t;}
      case "button":case "tab":{
        boolean selected=n.optBoolean(3);
        TextView v=button(name,selected,()->event(f,n.getJSONArray(2)));
        v.setSelected(selected);
        if(type.equals("tab")){v.setTextColor(selected?AQUA:INK);v.setBackground(selected?surface(CARD,14):null);}
        if(!n.optBoolean(4,true)){v.setEnabled(false);v.setAlpha(.4f);}
        return v;}
      case "row":{
        LinearLayout row=box(true);JSONArray nodes=n.getJSONArray(1);
        for(int i=0;i<nodes.length();i++)weight(row,node(f,nodes.getJSONArray(i)));
        return row;}
      case "edit":{
        EditText t=field(n.getString(2),n.getString(3));
        f.widgets.put(name,t);
        switch(n.getString(4)){
          case "secret":
            t.setSingleLine(true);
            t.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
            t.setTransformationMethod(android.text.method.PasswordTransformationMethod.getInstance());
            t.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
            t.setSaveEnabled(false);
            t.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
            break;
          case "single":t.setSingleLine(true);t.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);break;
          case "url":t.setSingleLine(true);t.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_URI);break;
          case "digits":t.setInputType(InputType.TYPE_CLASS_NUMBER);break;
          case "phone":t.setInputType(InputType.TYPE_CLASS_PHONE);break;
          case "locked":t.setEnabled(false);break;
          case "lines":t.setMinLines(4);t.setMaxLines(10);t.setGravity(Gravity.TOP|Gravity.START);break;
        }
        t.addTextChangedListener(new TextWatcher(){
          public void beforeTextChanged(CharSequence s,int a,int b,int c){}
          public void onTextChanged(CharSequence s,int a,int b,int c){}
          public void afterTextChanged(Editable s){f.changed();}
        });
        return t;}
      case "switch":{
        Switch t=new Switch(this);t.setText(n.getString(2));t.setTextColor(INK);
        t.setMinHeight(dp(48));t.setTextSize(16);t.setChecked(n.getBoolean(3));f.widgets.put(name,t);
        if(!n.isNull(4))t.setOnCheckedChangeListener((v,b)->safe(()->event(f,n.getJSONArray(4))));
        return t;}
      case "rule":{
        LinearLayout l=box(true);
        TextView t=button(name,false,()->event(f,n.getJSONArray(2)));
        boolean active=n.getBoolean(3);
        t.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);t.setAlpha(active?1f:.58f);
        weight(l,t);
        Switch sw=new Switch(this);sw.setMinHeight(dp(48));sw.setContentDescription("Enable "+name);sw.setChecked(active);
        sw.setOnCheckedChangeListener((v,b)->safe(()->{
          f.form.put("_checked",b);event(f,n.getJSONArray(4));t.setAlpha(b?1f:.58f);
        }));
        l.addView(sw);return l;}
      case "choose":case "segments":{
        JSONArray names=n.getJSONArray(2);int index=n.getInt(3);f.form.put(name,index);
        if(type.equals("choose")){
          TextView select=button(names.getString(index),false,()->{});
          select.setOnClickListener(v->safe(()->{
            LinearLayout choices=sheet();Dialog d=popup("Choose",choices);
            for(int i=0;i<names.length();i++){
              int idx=i;
              add(choices,button(names.getString(i),i==f.form.optInt(name),()->{
                f.form.put(name,idx);select.setText(names.getString(idx));d.dismiss();
              }));
            }
          }));return select;
        }
        LinearLayout strip=box(true);
        for(int i=0;i<names.length();i++){
          int idx=i;
          TextView choice=button(names.getString(i),index==i,()->{
            f.form.put(name,idx);
            for(int k=0;k<strip.getChildCount();k++)style(strip.getChildAt(k),idx==k);
          });choice.setSelected(i==index);weight(strip,choice);
        }return strip;}
      case "slot":case "focus":{
        LinearLayout l=box(false);f.widgets.put(name,l);
        if(type.equals("focus")){
          render(f,l,n.getJSONArray(3));
          l.getViewTreeObserver().addOnWindowFocusChangeListener(focused->{
            if(focused&&l.isAttachedToWindow())safe(()->event(f,n.getJSONArray(2)));
          });
        }return l;}
      case "live":case "status":{
        boolean live=type.equals("live");
        TextView t=label(n.getString(2),15,AQUA);f.widgets.put(live?"status":name,t);
        if(live)t.post(new Runnable(){public void run(){
          if(!t.isAttachedToWindow()||isDestroyed())return;
          if(active&&f==top())safe(()->event(f,n.getJSONArray(1)));
          t.postDelayed(this,1500);
        }});
        return t;}
      case "date":return label(new Date(n.getLong(1))+"   ·   "+n.getString(2),12,SOFT);
      case "category":return label(name,14,tint[n.getInt(2)]);
      case "card":{
        LinearLayout card=box(false),line=box(true);
        card.setPadding(dp(5),dp(3),dp(5),dp(3));card.setBackground(surface(CARD,16));
        weight(line,single(name,16,INK,true));line.addView(label(n.getString(2),13,tint[n.getInt(3)]));
        card.addView(line);card.addView(single(n.getString(4),14,SOFT,false));
        TextView time=single(DateFormat.getDateTimeInstance(3,3).format(new Date(n.getLong(5)))+"   ·   "+n.getString(6),11,SOFT,false);
        time.setPadding(dp(8),0,dp(8),dp(3));card.addView(time);
        card.setFocusable(true);card.setOnClickListener(v->safe(()->event(f,n.getJSONArray(7))));return card;}
      case "more":{
        moreAction=n.getJSONArray(1);moreAtTop="top".equals(n.optString(2));
        TextView t=label("Loading more…",12,SOFT);t.setGravity(Gravity.CENTER);t.setPadding(0,dp(10),0,dp(10));
        return t;}
      case "stack":{
        LinearLayout l=box(false);render(f,l,n.getJSONArray(1));return l;}
      case "bubble":{
        boolean out=n.getBoolean(3);
        LinearLayout wrap=box(false);wrap.setGravity(out?Gravity.END:Gravity.START);
        LinearLayout b=box(false);b.setPadding(dp(12),dp(8),dp(12),dp(8));
        b.setBackground(surface(out?0xff7c4dff:0xff2b2d31,22));
        int max=(int)(getResources().getDisplayMetrics().widthPixels*0.78);
        TextView body=label(name,16,Color.WHITE);body.setMaxWidth(max);b.addView(body);
        String status=n.optString(6);
        TextView time=label(DateFormat.getDateTimeInstance(3,3).format(new Date(n.getLong(2)))+(status.isEmpty()?"":"   ·   "+status),11,out?0xccffffff:(n.getInt(4)==4?tint[4]:SOFT));
        b.addView(time);
        b.setOnClickListener(v->safe(()->event(f,n.getJSONArray(5))));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-2,-2);lp.setMargins(0,dp(3),0,dp(3));
        lp.gravity=out?Gravity.END:Gravity.START;
        wrap.addView(b,lp);return wrap;}
      case "empty":{
        LinearLayout l=box(false);l.setGravity(Gravity.CENTER);l.setPadding(0,dp(66),0,dp(66));
        ImageView icon=new ImageView(this);
        icon.setImageResource(getResources().getIdentifier("conversation","drawable",getPackageName()));
        icon.setColorFilter(AQUA);icon.setBackground(surface(CARD,30));icon.setPadding(dp(15),dp(15),dp(15),dp(15));
        l.addView(icon,new LinearLayout.LayoutParams(dp(60),dp(60)));l.addView(label(name,21,INK));
        l.addView(label(n.getString(2),14,SOFT));l.addView(node(f,n.getJSONArray(3)));return l;}
      case "meter":{
        int color=tint[n.getInt(2)];LinearLayout l=box(false);add(l,label(name,15,color));
        ProgressBar b=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        b.setMax(n.getInt(4));b.setProgress(n.getInt(3));
        b.setProgressTintList(android.content.res.ColorStateList.valueOf(color));
        l.addView(b,new LinearLayout.LayoutParams(-1,dp(8)));l.setPadding(0,dp(8),0,dp(10));return l;}
      default:throw new Exception("Unknown native control");
    }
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
    privacy(getWindow());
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

    if (state!=null) safe(()->this.state=new JSONObject(state.getString("navigation","{}")));
    long id=this instanceof Notice?getIntent().getLongExtra("row",-1):-1;
    if(this instanceof Notice&&getIntent().hasExtra("draft"))safe(()->{
      String n=getIntent().getStringExtra("draft");
      event(home,a("compose",n,((JSONArray)DispatchJob.change(this,a("agentRead",n))).getString(5)));
    });
    else if (id>0&&state==null) safe(()->event(home,a("view",id)));
    else if(Intent.ACTION_SENDTO.equals(getIntent().getAction())&&getIntent().getData()!=null){
      String addr=getIntent().getData().getSchemeSpecificPart().split("\\?",-1)[0];
      safe(()->event(home,a("compose",addr,getIntent().getStringExtra("sms_body"))));
    }else if(!on("intro2")){
      p.edit().putBoolean("intro",true).putBoolean("intro2",true).apply();
      safe(()->event(home,a("welcome")));
    }
  }
  public void onSaveInstanceState(Bundle b){
    super.onSaveInstanceState(b);
    b.putString("navigation",state.toString());
  }
  public void onResume() {
    super.onResume();
    active = true;
    Smart.visible = true;
    MmsText.resume(this);
    syncSms();
    io.execute(()->DispatchJob.schedule(getApplicationContext()));
    Smart.drain(this);
    IntentFilter f = new IntentFilter("local.filter.UPDATE");
    if (Build.VERSION.SDK_INT >= 33) registerReceiver(receiver, f, Context.RECEIVER_NOT_EXPORTED);
    else registerReceiver(receiver, f);
    show();
    if ("local.filter.REVIEWS".equals(getIntent().getAction())) {
      getIntent().setAction(null);
      safe(()->event(home,a("background")));
    }
  }

  static final java.util.concurrent.atomic.AtomicBoolean syncing=new java.util.concurrent.atomic.AtomicBoolean();
  void syncSms(){
    if(!granted("READ_SMS")||!syncing.compareAndSet(false,true))return;
    Context app=getApplicationContext();
    io.execute(()->{
      try{
        Delivery.recoverHeld(app);
        int count=history(app,true);
        if(count>0)refresh(app);
      }catch(Exception e){error(app,e);}
      finally{syncing.set(false);}
    });
  }
  public void onPause() {
    active = false;
    Smart.visible = false;
    ReviewJob.scheduleIfNeeded(this);
    unregisterReceiver(receiver);
    super.onPause();
  }


  public void onBackPressed(){safe(()->event(home,a("back")));}
  boolean granted(String permission) {
    return checkSelfPermission("android.permission." + permission) == 0;
  }

  boolean listening() {
    return getSystemService(NotificationManager.class)
        .isNotificationListenerAccessGranted(new ComponentName(this, Chats.class));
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
    if(k==42){
      if(result==RESULT_OK&&data!=null&&data.getData()!=null)safe(()->{
        try(android.database.Cursor contact=getContentResolver().query(data.getData(),
            new String[]{ContactsContract.CommonDataKinds.Phone.NUMBER},null,null,null)){
          if(contact!=null&&contact.moveToFirst())top().patch("to",contact.getString(0));
        }
      });return;
    }
    if(k==44){show();return;}
    if (k == 21) {
      syncSms();
      toast(Delivery.primary(this)?"Direct SMS and screening enabled":"Companion mode · choose Spam Denied for direct SMS");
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

  public void onRequestPermissionsResult(int code,String[] names,int[] results){
    super.onRequestPermissionsResult(code,names,results);
    if(code==46)syncSms();
    if(code==43){safe(()->event(top(),a("check50",true)));return;}
    if(results.length>0&&results[0]==0){
      if(code==13)safe(()->event(top(),a("import")));
      else show();
    }else safe(()->event(top(),a("permissionDenied")));
  }
}
