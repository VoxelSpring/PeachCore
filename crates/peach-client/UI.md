# 游戏自定义 HUD

在游戏状态中保存 `Vec<Widget>`。控件按声明顺序绘制，后面的交互控件优先接收点击。系统菜单、摇杆等内置控件优先于游戏控件。暂停、结算和校色时隐藏游戏控件。

对已绑定键盘操作的控件调用 `.shortcut("Q")` 可以为桌面端加上按键提示。该方法只改变按键名称的显示，宿主仍从动作队列读取输入。用 `Overlay::touch_objective` 覆盖触屏操作说明，通过 `action_labels` 定制按钮文字。[编辑器原生预览](../../tools/editor/native/src/preview.rs) 同时使用了三种接口。

~~~rust
use peach_client::ui::{UiEvent, Widget};

fn inventory(count: u32) -> Vec<Widget> {
    vec![
        Widget::label("count", format!("余量 {count}"))
            .place([0., 0.], [16., 72.], [90., 48.]),
        Widget::button("bag", "背包")
            .place([0., 0.], [114., 72.], [80., 48.]),
        Widget::slider("gain", "音量", 0.5)
            .place([0., 0.], [202., 72.], [98., 48.]),
    ]
}
~~~

在 `impl Game` 中提供控件列表，按稳定的控件 ID 处理事件。ID 使用非空静态字符串。重复时只显示第一个。动态文字可以直接通过 `widget.text = format!("余量 {count}").into()` 更新。

~~~rust
fn widgets(&self) -> &[Widget] {
    &self.widgets
}

fn ui_event(&mut self, event: UiEvent) {
    match event {
        UiEvent::Click("bag") => self.bag_open = !self.bag_open,
        UiEvent::Change("gain", value) => {
            self.gain = value;
            if let Some(w) = self.widgets.iter_mut().find(|w| w.id == "gain") {
                w.set_value(value);
            }
        }
        _ => {}
    }
}
~~~

`place(anchor, offset, size)` 先对齐控件与安全区的同一相对位置，再应用逻辑单位偏移。`[0., 0.]` 对齐左上角，`[1., 1.]` 对齐右下角。尺寸至少为 48 × 48，位置和大小会限制在可用区域。用 `hud.layout_with_widgets_json(width, height, game.widgets())` 检查带有 `ui/` 前缀的控件、交叠、焦点、滑块数值和缺字。

带图示的资源或工具按钮可以使用通用的 `WidgetIcon` 与独立副文本，不需要导入贴图或提交世界模型：

~~~rust
use peach_client::ui::{Widget, WidgetIcon};

let tile = Widget::button("stone", "青石")
    .icon(WidgetIcon::Cube {
        top: [190, 205, 211],
        left: [95, 123, 135],
        right: [133, 159, 169],
    })
    .detail("24 / 999")
    .selected(true)
    .muted(false)
    .place([0.5, 1.], [0., -16.], [96., 88.]);
~~~

`icon` 的三面色为 sRGB，由 HUD 几何绘制。近方形控件将图示、名称与副文本从上到下分层，宽行采用左图右文；原有未使用这些 builder 的按钮保持原样。`selected` 用完整边框表示持久选择，与键盘焦点外圈分别绘制；`muted` 仅弱化内容，不禁用点击和焦点，因此数量为零的资源仍可被选择。图示按钮上的桌面 `shortcut` 单独显示为按键标记。布局报告为每个控件增加 `selected`、`muted`、`icon`（`"cube"` 或 null）和 `detail` 字段，副文本也参与缺字检查。

鼠标或手指在同一按钮按下并松开才产生点击。拖动滑块给出 0 至 1 的建议值，游戏调用 `set_value` 接受修改。Tab 和 Shift+Tab 切换焦点，Enter 激活按钮，左右方向键每次调整 5%。第一人称模式按 Tab 可释放已捕获的鼠标并进入控件。输入回调即时执行，若事件会改变玩法，应由游戏记录并在下一次 `tick` 消费，以便回放。

宿主打开需要鼠标操作的背包、工具面板时，可让 `Game::pointer_ui()` 返回 true（默认 false）。引擎会释放鼠标捕获并取消已经按住的世界指针动作，控件继续正常接收点击；点击面板空白处不会重新捕获鼠标或触发世界操作。面板关闭后，第一次点击仅恢复第一人称捕获，后续点击才产生世界动作。该方法只声明输入模式，面板开关及游戏暂停规则仍由宿主拥有。
