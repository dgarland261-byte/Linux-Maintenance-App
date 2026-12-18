"""Native WinUI 3 frontend. Dynamic values never enter the XAML parser."""
import sys
import traceback
from win32more.winui3 import XamlApplication
from win32more.Microsoft.UI.Xaml import Window, FrameworkElement, DispatcherTimer
from win32more.Microsoft.UI.Xaml.Controls import Button, TextBox, TextBlock
from win32more.Microsoft.UI.Xaml.Markup import XamlReader
from win32more.Windows.Foundation import TimeSpan
from win32more.Windows.Graphics import SizeInt32
from app import Session, CARDS, COLORS, HINTS, core


class Desktop(XamlApplication):
    def OnLaunched(self, args):
        try:
            self.window = Window()
            self.window.Title = "Maintenance"
            self.window.AppWindow.Resize(SizeInt32(Width=1040, Height=830))
            self.session = Session(self.render)
            self.timer = DispatcherTimer()
            self.timer.Interval = TimeSpan(Duration=1000000)
            self.timer.Tick += self.poll
            self.render()
            self.window.Activate()
            if "--smoke-test" in sys.argv:
                self.session.go("memory")
                self.session.go("run")
        except Exception:
            traceback.print_exc()
            self.Exit()

    def poll(self, *_):
        self.session.poll()
        if self.session.page == "busy":
            self.progress.Text = self.session.note
        else:
            self.timer.Stop()
            if "--smoke-test" in sys.argv:
                if self.session.history[0][2].state == "Complete":
                    print("SMOKE_OK", flush=True)
                self.Exit()

    def click(self, action):
        def handle(sender, event):
            path = self.destination.Text if self.session.page == "save" else ""
            self.session.go(action, path)
        return handle

    def render(self):
        s = self.session
        theme, bg, panel = ("Dark", "#141521", "#202133") if s.dark else ("Light", "#F6F7FC", "White")
        actions, fields = [], []

        def bind(key):
            actions.append(key)
            return f"B{len(actions)}"

        def button(key, title):
            primary = 'Background="#6244D9" Foreground="White"' if key in ("create", "run", "review", "save") else ""
            return f'<Button x:Name="{bind(key)}" {primary} Padding="16,10" CornerRadius="9" Content="{title.replace("&", "&amp;")}"/>'

        nav = ""
        if s.page != "busy":
            if s.page != "home":
                nav += button("home", "Overview")
            if s.page != "history":
                nav += button("history", "History")
            nav += button("theme", "Light" if s.dark else "Dark")
        if s.page == "home":
            body = f"""
            <Grid CornerRadius="18" Height="204" Background="#342B87">
              <Image Source="ms-appx:///assets/alpine.png" Stretch="Fill"/>
              <StackPanel Margin="30,0" VerticalAlignment="Center" Spacing="12">
                <TextBlock Text="System overview" FontSize="32" Foreground="White" FontWeight="Bold"/>
                <TextBlock Text="Run five checks in one diagnostic report." Foreground="#E3E0FF" FontSize="15"/>
                <Button x:Name="{bind('report')}" Padding="18,11" CornerRadius="10" Background="White" Foreground="#48349F" Content="Run diagnostics"/>
              </StackPanel>
            </Grid>
            <Grid><TextBlock Text="Individual checks" FontSize="21" FontWeight="SemiBold"/>
            <TextBlock HorizontalAlignment="Right" Text="Read-only"/></Grid>
            <VariableSizedWrapGrid Orientation="Horizontal" ItemWidth="304" ItemHeight="157" MaximumRowsOrColumns="3">"""
            for i, key in enumerate(CARDS):
                title = core.TITLES[key].replace("&", "&amp;")
                glyph = ("E7F8", "EDA2", "E950", "E83F", "E895", "E8B7")[i]
                body += f"""
                <Button x:Name="{bind(key)}" Background="{panel}" CornerRadius="15" Width="292" Height="145" Padding="18" HorizontalContentAlignment="Stretch">
                  <StackPanel Spacing="7">
                    <Border CornerRadius="12" Width="42" Height="42" Background="#16{COLORS[i]}" HorizontalAlignment="Left">
                      <FontIcon Glyph="&#x{glyph};" Foreground="#{COLORS[i]}"/>
                    </Border>
                    <TextBlock Text="{title}" FontWeight="SemiBold" FontSize="18"/>
                    <TextBlock Text="{HINTS[i]}" Opacity="0.8"/>
                  </StackPanel>
                </Button>"""
            body += "</VariableSizedWrapGrid>"
        else:
            body = ""
            for kind, value in s.content():
                if kind == "input":
                    body += '<TextBox x:Name="Destination"/>'
                elif kind == "meter":
                    body += f'<ProgressBar Value="{min(100,max(0,value))}"/>'
                elif kind in ("title", "text", "progress", "details"):
                    fields.append((kind, value))
                    body += f'<TextBlock x:Name="T{len(fields)}" FontSize="{26 if kind=="title" else 15}" TextWrapping="Wrap" IsTextSelectionEnabled="True"/>'
                else:
                    body += button(kind, value)
        markup = f"""
        <Grid xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Background="{bg}" RequestedTheme="{theme}">
          <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="*"/></Grid.RowDefinitions>
          <Grid Background="{panel}" Padding="24,14"><TextBlock Text="Maintenance" FontWeight="Bold" FontSize="20" VerticalAlignment="Center"/>
            <StackPanel HorizontalAlignment="Right" Orientation="Horizontal" Spacing="8">{nav}</StackPanel>
          </Grid>
          <ScrollViewer Grid.Row="1"><StackPanel MaxWidth="912" Margin="20,24" Spacing="16">{body}</StackPanel></ScrollViewer>
        </Grid>"""
        root = XamlReader.Load(markup).as_(FrameworkElement)
        for i, key in enumerate(actions, 1):
            control = root.FindName(f"B{i}").as_(Button)
            control.Click += self.click(key)
        for i, (kind, value) in enumerate(fields, 1):
            block = root.FindName(f"T{i}").as_(TextBlock)
            block.Text = value
            if kind == "progress":
                self.progress = block
                self.timer.Start()
        if s.page == "save":
            self.destination = root.FindName("Destination").as_(TextBox)
            self.destination.Text = s.path
        self.window.Content = root


def run():
    XamlApplication.Start(Desktop)
