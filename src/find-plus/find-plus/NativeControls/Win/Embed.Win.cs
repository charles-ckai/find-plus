using System;
using System.Text;
using System.Windows.Controls;
using System.Windows.Forms.Integration;
using Avalonia.Controls.Platform;
using Avalonia.Platform;

namespace find_plus.NativeControls.Win;

public class EmbedWin : INativeDemoControl
{
    private System.Windows.Controls.UserControl _userControl;


    public EmbedWin(System.Windows.Controls.UserControl userControl)
    {
        _userControl = userControl;
    }


    public IPlatformHandle CreateControl(IPlatformHandle parent, Func<IPlatformHandle> createDefault)
    {
        var elementHost = new ElementHost();
        elementHost.Child = _userControl;

        return new Win32WindowControlHandle(elementHost.Handle, "Hndl", () =>
        {
            elementHost.Child = null;
        });
    }
    internal class Win32WindowControlHandle : PlatformHandle, INativeControlHostDestroyableControlHandle
    {
        private Action closeBefore;
        public Win32WindowControlHandle(IntPtr handle, string descriptor, Action closeBefore) : base(handle, descriptor)
        {
            this.closeBefore = closeBefore;
        }

        public void Destroy()
        {
            closeBefore?.Invoke();
            _ = WinApi.DestroyWindow(Handle);
        }
    }
}


