package local.filter;

import android.content.Context;
import android.graphics.*;
import android.view.*;

final class ColorWheelView extends View {
  interface Listener { void onColor(int argb, float h, float s); }
  private final Paint wheelPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
  private final Paint satPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
  private final Paint ringPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
  private final Paint fillPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
  private float hue = 250f, sat = 0.7f, val = 1.0f;
  private float cx, cy, radius;
  private Listener listener;

  ColorWheelView(Context c) {
    super(c);
    ringPaint.setStyle(Paint.Style.STROKE);
    ringPaint.setStrokeWidth(6f);
    ringPaint.setColor(Color.WHITE);
    fillPaint.setStyle(Paint.Style.FILL);
  }

  void setListener(Listener l) { this.listener = l; }

  void setColor(int argb) {
    float[] hsv = new float[3];
    Color.colorToHSV(argb, hsv);
    hue = hsv[0];
    sat = hsv[1];
    val = Math.max(0.15f, hsv[2]);
    invalidate();
  }

  void setValue(float v) {
    val = Math.max(0.05f, Math.min(1f, v));
    invalidate();
    if (listener != null) listener.onColor(currentColor(), hue, sat);
  }

  int currentColor() {
    return Color.HSVToColor(new float[]{hue, sat, val});
  }

  @Override protected void onSizeChanged(int w, int h, int ow, int oh) {
    cx = w * 0.5f;
    cy = h * 0.5f;
    radius = Math.max(10f, Math.min(w, h) * 0.46f);
    int[] colors = {Color.RED, Color.YELLOW, Color.GREEN, Color.CYAN, Color.BLUE, Color.MAGENTA, Color.RED};
    wheelPaint.setShader(new SweepGradient(cx, cy, colors, null));
    satPaint.setShader(new RadialGradient(cx, cy, radius, Color.WHITE, 0x00ffffff, Shader.TileMode.CLAMP));
  }

  @Override protected void onDraw(Canvas canvas) {
    canvas.drawCircle(cx, cy, radius, wheelPaint);
    canvas.drawCircle(cx, cy, radius, satPaint);
    double rad = Math.toRadians(hue);
    float tx = cx + (float)(Math.cos(rad) * sat * radius);
    float ty = cy + (float)(Math.sin(rad) * sat * radius);
    fillPaint.setColor(currentColor());
    canvas.drawCircle(tx, ty, 20f, fillPaint);
    canvas.drawCircle(tx, ty, 20f, ringPaint);
  }

  @Override public boolean onTouchEvent(MotionEvent ev) {
    if (ev.getAction() == MotionEvent.ACTION_DOWN || ev.getAction() == MotionEvent.ACTION_MOVE) {
      getParent().requestDisallowInterceptTouchEvent(true);
      float dx = ev.getX() - cx, dy = ev.getY() - cy;
      float dist = (float)Math.hypot(dx, dy);
      sat = Math.min(1f, dist / Math.max(1f, radius));
      float deg = (float)Math.toDegrees(Math.atan2(dy, dx));
      if (deg < 0) deg += 360f;
      hue = deg;
      invalidate();
      if (listener != null) listener.onColor(currentColor(), hue, sat);
      return true;
    }
    return super.onTouchEvent(ev);
  }
}
