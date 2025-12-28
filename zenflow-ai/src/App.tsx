import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

// Types matching Rust ClickContext
interface ClickContext {
  x: number;
  y: number;
  process_name: string;
  window_title: string;
  app_type: "Editor" | "Browser" | "Office" | "Terminal" | "Unknown";
  control_type: "Edit" | "Document" | "PasswordBox" | "ComboBox" | "Button" | "Link" | "Text" | "Group" | "Pane" | "Unknown";
  is_input_field: boolean;
}

function App() {
  const [context, setContext] = useState<ClickContext | null>(null);
  const [mode, setMode] = useState<"Instant" | "LongPress">("Instant");
  const [autoFollow, setAutoFollow] = useState(true);

  useEffect(() => {
    // Get initial state
    invoke<string>("get_mode").then((m) => setMode(m as any));
    invoke<boolean>("get_auto_follow").then((f) => setAutoFollow(f));

    // Listen for click context events
    const unlistenContext = listen<ClickContext>("click-context", (event) => {
      setContext(event.payload);
    });

    // Listen for backend auto-follow changes (e.g. manual drag detection)
    const unlistenFollow = listen<boolean>("auto-follow-changed", (event) => {
      setAutoFollow(event.payload);
    });

    return () => {
      unlistenContext.then((fn) => fn());
      unlistenFollow.then((fn) => fn());
    };
  }, []);

  const toggleMode = async () => {
    const newMode = mode === "Instant" ? "LongPress" : "Instant";
    setMode(newMode);
    await invoke("set_mode", { mode: newMode });
  };

  const toggleFollow = async () => {
    const newFollow = !autoFollow;
    setAutoFollow(newFollow);
    await invoke("set_auto_follow", { follow: newFollow });
  };

  // Hide window when clicking outside or pressing Escape
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        invoke("hide_window");
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  // Get badge class based on app type
  const getBadgeClass = (appType: string) => {
    const classes: Record<string, string> = {
      Editor: "badge-editor",
      Browser: "badge-browser",
      Office: "badge-office",
      Terminal: "badge-terminal",
      Unknown: "badge-unknown",
    };
    return classes[appType] || "badge-unknown";
  };

  // Get control type display name
  const getControlTypeName = (controlType: string) => {
    const names: Record<string, string> = {
      Edit: "输入框",
      Document: "文档区",
      PasswordBox: "密码框",
      ComboBox: "下拉框",
      Button: "按钮",
      Link: "链接",
      Text: "文本",
      Group: "交互区域",
      Pane: "面板",
      Unknown: "未知",
    };
    return names[controlType] || controlType;
  };

  return (
    <div className="h-full p-2">
      <div className="glass-container h-full p-3 flex flex-col gap-2">
        {/* Header */}
        <div className="drag-region flex items-center justify-between">
          <h1 className="text-sm font-semibold text-slate-200">
            ✨ ZenFlow AI
          </h1>
          <div className="flex items-center gap-2 no-drag">
            <button
              onClick={toggleFollow}
              title={autoFollow ? "跟随鼠标" : "固定位置"}
              className={`text-[10px] px-2 py-0.5 rounded-full border transition-all ${autoFollow
                ? "bg-green-500/10 text-green-400 border-green-500/30"
                : "bg-orange-500/10 text-orange-400 border-orange-500/30"
                }`}
            >
              {autoFollow ? "📍 跟随" : "📌 固定"}
            </button>
            <button
              onClick={toggleMode}
              className={`text-[10px] px-2 py-0.5 rounded-full border transition-all ${mode === "Instant"
                ? "bg-blue-500/10 text-blue-400 border-blue-500/30"
                : "bg-purple-500/10 text-purple-400 border-purple-500/30"
                }`}
            >
              {mode === "Instant" ? "⚡ 立即" : "⏳ 长按"}
            </button>
            <button
              onClick={() => invoke("hide_window")}
              className="w-5 h-5 flex items-center justify-center rounded-full bg-slate-700/50 hover:bg-red-500/50 text-slate-400 hover:text-white transition-colors text-xs"
            >
              ✕
            </button>
          </div>
        </div>

        {/* Content */}
        {context ? (
          <div className="flex flex-col gap-2 text-xs">
            {/* Process info */}
            <div className="flex items-center gap-2">
              <span className={`badge ${getBadgeClass(context.app_type)}`}>
                {context.app_type}
              </span>
              <span className="text-slate-300 font-mono truncate">
                {context.process_name}
              </span>
            </div>

            {/* Control type */}
            <div className="flex items-center gap-2 text-slate-400">
              <span>控件:</span>
              <span className="text-slate-300">
                {getControlTypeName(context.control_type)}
              </span>
              {context.is_input_field && (
                <span className="input-indicator">可输入</span>
              )}
            </div>

            {/* Coordinates (debug) */}
            <div className="text-slate-500 text-[10px]">
              坐标: ({context.x}, {context.y})
            </div>
          </div>
        ) : (
          <div className="flex items-center justify-center flex-1 text-slate-500 text-xs">
            等待点击事件...
          </div>
        )}
      </div>
    </div>
  );
}

export default App;
