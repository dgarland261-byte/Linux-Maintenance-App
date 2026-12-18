"""Tk desktop frontend for Linux."""
import sys
import tkinter as tk
from tkinter import ttk
from tkinter.scrolledtext import ScrolledText
from PIL import Image, ImageTk, ImageDraw
from app import Session, CARDS, COLORS, HINTS, BASE, core


class Desktop:
    def __init__(self, root):
        self.root = root
        root.title("Maintenance")
        root.geometry("1010x750")
        root.minsize(600, 520)
        self.icon = tk.PhotoImage(file=BASE / "assets/maintenance.png").subsample(8)
        root.iconphoto(True, self.icon)
        self.banner = Image.open(BASE / "assets/alpine.png")
        self.session = Session(self.render)
        self.render()
        self.poll()

    def poll(self):
        self.session.poll()
        if self.session.page == "busy":
            self.progress.configure(text=self.session.note)
        self.root.after(100, self.poll)

    def go(self, key):
        path = self.destination.get() if self.session.page == "save" else ""
        self.session.go(key, path)

    def button(self, parent, key, label, primary=False):
        return tk.Button(parent, text=label, command=lambda: self.go(key),
                         font=("DejaVu Sans", 10, "bold"), relief="flat", bd=0,
                         padx=17, pady=10, cursor="hand2", highlightthickness=0,
                         bg="#6346da" if primary else self.panel,
                         fg="white" if primary else self.ink,
                         activebackground="#e6e1ff", activeforeground="#402995")

    def render(self):
        for widget in self.root.winfo_children():
            widget.destroy()
        s = self.session
        if s.dark:
            self.bg, self.panel, self.ink, self.muted = "#141521", "#222336", "#fcfcff", "#c0c3de"
        else:
            self.bg, self.panel, self.ink, self.muted = "#f5f6fc", "#ffffff", "#1e2137", "#595f7c"
        self.root.configure(bg=self.bg)
        bar = tk.Frame(self.root, bg=self.panel, padx=26, pady=12)
        bar.pack(fill="x")
        tk.Label(bar, image=self.icon, compound="left", text="  Maintenance",
                 bg=self.panel, fg=self.ink, font=("DejaVu Sans", 15, "bold")).pack(side="left")
        if s.page != "busy":
            self.button(bar, "theme", "☀" if s.dark else "☾").pack(side="right")
            if s.page != "history":
                self.button(bar, "history", "History").pack(side="right")
            if s.page != "home":
                self.button(bar, "home", "Overview").pack(side="right")
        if s.page == "home":
            self.canvas = tk.Canvas(self.root, bg=self.bg, highlightthickness=0)
            self.canvas.pack(fill="both", expand=True)
            self.canvas.bind("<Configure>", self.home)
            return

        body = tk.Frame(self.root, bg=self.panel, padx=22, pady=16)
        body.pack(fill="both", expand=True, padx=28, pady=22)
        if s.page == "history":
            canvas = tk.Canvas(body, bg=self.panel, highlightthickness=0)
            scroll = ttk.Scrollbar(body, command=canvas.yview)
            scroll.pack(side="right", fill="y")
            canvas.configure(yscrollcommand=scroll.set)
            canvas.pack(fill="both", expand=True)
            body = tk.Frame(canvas, bg=self.panel)
            canvas.create_window(0, 0, anchor="nw", window=body)
            body.bind("<Configure>", lambda _: canvas.config(scrollregion=canvas.bbox("all")))
        for kind, value in s.content():
            if kind in ("title", "text", "progress"):
                label = tk.Label(body, bg=self.panel, fg=self.ink, justify="left", text=value,
                                 font=("DejaVu Sans", 17, "bold") if kind=="title" else ("DejaVu Sans", 11),
                                 anchor="w", wraplength=max(450, self.root.winfo_width()-130))
                label.pack(fill="x", pady=7)
                if kind == "progress":
                    self.progress = label
            elif kind == "input":
                self.destination = tk.Entry(body, font=("DejaVu Sans", 11))
                self.destination.insert(0, value)
                self.destination.pack(fill="x", pady=10)
            elif kind == "details":
                output = ScrolledText(body, wrap="word", bg=self.bg, fg=self.ink, relief="flat",
                                      font=("DejaVu Sans Mono", 10), padx=14, pady=14)
                output.insert("1.0", value)
                output.configure(state="disabled")
                output.pack(fill="both", expand=True, pady=8)
            elif kind == "meter":
                ttk.Progressbar(body, value=value).pack(fill="x")
            else:
                self.button(body, kind, value, kind in ("save","create","run","review")).pack(anchor="w", pady=3)

    def home(self, event):
        c = self.canvas
        c.delete("all")
        w, h = event.width, event.height
        margin = 30 if w>700 else 16
        width = w - margin*2
        height = min(206, int(h*.30))
        art = self.banner.resize((width, height), Image.Resampling.LANCZOS).convert("RGBA")
        mask = Image.new("L", art.size)
        ImageDraw.Draw(mask).rounded_rectangle((0,0,width-1,height-1), radius=18, fill=255)
        art.putalpha(mask)
        self.photo = ImageTk.PhotoImage(art)
        c.create_image(margin, 18, image=self.photo, anchor="nw")

        def text(x, y, label, size, color, bold=False, tag=""):
            c.create_text(x, y, anchor="w", text=label, font=("DejaVu Sans",size,"bold" if bold else "normal"),
                          fill=color, tags=tag)

        def link(tag):
            c.tag_bind(tag, "<Button-1>", lambda _: self.go(tag))
            c.tag_bind(tag, "<Enter>", lambda _: c.config(cursor="hand2"))
            c.tag_bind(tag, "<Leave>", lambda _: c.config(cursor=""))

        def box(x, y, dx, dy, color, tag):
            c.create_polygon(x+9,y+9,x+dx-9,y+9,x+dx-9,y+dy-9,x+9,y+dy-9,outline=color,fill=color,
                               width=18,joinstyle="round",tags=tag)

        x = margin+26
        text(x, 18+height*.25, "System overview", 22 if w>720 else 17, "white", True)
        text(x, 18+height*.46, "Five checks in one diagnostic report.", 10, "#f0edff")
        y = 18+height*.62
        box(x,y,184,40,"white","report")
        text(x+16,y+20,"ϟ   Run diagnostics",11,"#48349f",True,"report")
        link("report")
        text(margin, height+52,"Individual checks",14,self.ink,True)
        text(w-margin-105,height+52,"✓  Read-only",10,"#249e85",True)
        cols = 3 if w>=795 else 2
        gap = 14
        dx = (width-(cols-1)*gap)/cols
        dy = min(158,(h-height-98)/(6//cols)-gap)
        for i, key in enumerate(CARDS):
            x, y = margin+(i%cols)*(dx+gap), height+82+(i//cols)*(dy+gap)
            box(x,y,dx,dy,self.panel,key)
            color = "#"+COLORS[i]
            if dy>=102:
                text(x+18,y+dy*.22,("▣","◩","▦","ϟ","⟳","▤")[i],19,color,True,key)
                text(x+dx-35,y+dy*.22,"↗",13,self.muted,False,key)
            text(x+18,y+dy*.55 if dy>=102 else y+dy*.32,core.TITLES[key],12,self.ink,True,key)
            text(x+18,y+dy*.79,HINTS[i],10,self.muted,False,key)
            link(key)


def run():
    root = tk.Tk()
    app = Desktop(root)
    root.protocol("WM_DELETE_WINDOW", lambda: (app.session.cancel.set(), root.destroy()))
    if "--smoke-test" in sys.argv:
        root.update()
        assert app.canvas.find_withtag("memory")
        app.go("memory")
        app.go("run")
        def verify():
            if app.session.page == "busy":
                root.after(100, verify)
            else:
                root.quit()
        root.after(200, verify)
        root.after(10000, root.quit)
    root.mainloop()
    if "--smoke-test" in sys.argv:
        assert app.session.history[0][2].state == "Complete"
        print("SMOKE_OK")
