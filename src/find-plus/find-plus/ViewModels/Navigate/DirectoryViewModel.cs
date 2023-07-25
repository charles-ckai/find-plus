using ReactiveUI;
using System;
namespace find_plus.ViewModels.Navigate
{
    public class DirectoryViewModel : ReactiveObject, IRoutableViewModel, IScreen
    {
        public RoutingState Router { get; } = new RoutingState();

        public IScreen HostScreen { get; }
        public string? UrlPathSegment => Guid.NewGuid().ToString().Substring(0, 5);


        public Avalonia.ReactiveUI.RoutedViewHost RouterControl { get; set; }


#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        public DirectoryViewModel(IScreen screen)
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        {
            HostScreen = screen;




            //MessageBus.Current.Listen<IApplicationContext>("currentDirectoryPathChanged").InvokeCommand(CurrentDirectoryPathChangedCommand);
        }

    }
}
