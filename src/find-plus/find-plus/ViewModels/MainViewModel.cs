using Avalonia.Controls;
using find_plus.Models.Navigates;
using find_plus.ViewModels.Navigate;
using ReactiveUI;
using Splat;
using System;
using System.IO;
using System.Reactive;

namespace find_plus.ViewModels
{
    public class MainViewModel : ReactiveObject, IScreen
    {
        public RoutingState Router { get; } = new RoutingState();
        private IApplicationContext _context;

        private FileTreeViewModel fileTreeViewModel { get; set; }
        private OpenFolderViewModel openFolderViewModel { get; set; }

#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        public MainViewModel()
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        {
            _context = Locator.Current.GetService<IApplicationContext>()!;

            NaviChangeCommand = ReactiveCommand.CreateFromObservable<NavigateIconInfo, IRoutableViewModel>((selectItem) =>
            {
                if (NavWidth.Value == 0)
                    NaviShowCommand?.Execute().Subscribe();
                return NavView(selectItem);

            });
            NavView(new NavigateIconInfo { index = 0 });
            NaviHideCommand = ReactiveCommand.Create<NavigateIconInfo>((para) =>
            {

                preNavWith = NavWidth;
                NavWidth = new GridLength(0);
            });
            NaviShowCommand = ReactiveCommand.Create<NavigateIconInfo>((para) =>
            {
                NavWidth = preNavWith;
                preNavWith = new GridLength(0);
            });
            NaviHideOrShowCommand = ReactiveCommand.Create<NavigateIconInfo>((para) =>
            {
                if (NavWidth.Value != 0)
                {
                    preNavWith = NavWidth;
                    NavWidth = new GridLength(0);
                }
                else
                {
                    NavWidth = preNavWith;
                    preNavWith = new GridLength(0);
                }
            });
            CurrentDirectoryPathChangedCommand = ReactiveCommand.Create<IApplicationContext>((param) =>
            {
                NavView(new NavigateIconInfo { index = 0 });

            });
            MessageBus.Current.Listen<NavigateIconInfo>("navChanged").InvokeCommand(NaviChangeCommand);
            MessageBus.Current.Listen<NavigateIconInfo>("Hide").InvokeCommand(NaviHideCommand);
            MessageBus.Current.Listen<NavigateIconInfo>("Show").InvokeCommand(NaviShowCommand);
            MessageBus.Current.Listen<NavigateIconInfo>("HideOrShow").InvokeCommand(NaviHideOrShowCommand);
            MessageBus.Current.Listen<IApplicationContext>("currentDirectoryPathChanged").InvokeCommand(CurrentDirectoryPathChangedCommand);


        }

        private IObservable<IRoutableViewModel> NavView(NavigateIconInfo selectItem)
        {
            switch (selectItem.index)
            {
                case 0:
                    if (string.IsNullOrWhiteSpace(_context.CurrentDirectoyPath) || !Directory.Exists(_context.CurrentDirectoyPath))
                    {
                        if (openFolderViewModel == null)
                            openFolderViewModel = new OpenFolderViewModel(this);
                        return Router.Navigate.Execute(openFolderViewModel);
                    }
                    else
                    {
                        if (fileTreeViewModel == null)
                        {
                            fileTreeViewModel = new FileTreeViewModel(this, _context.CurrentDirectoyPath);
                        }

                        return Router.Navigate.Execute(fileTreeViewModel);
                    }
                case 1:
                    return Router.Navigate.Execute(new SearchViewModel(this));
                default:
                    throw new ArgumentOutOfRangeException(nameof(selectItem));

            };
        }


        public FileTreeViewModel CreateOrUpdateFileTreeViewModelPath(string path)
        {
            if (fileTreeViewModel == null)
            {
                fileTreeViewModel = new FileTreeViewModel(this, _context.CurrentDirectoyPath);
            }
            else
            {
                fileTreeViewModel.CurrentDiretoryPath = path;
            }
            return fileTreeViewModel;
        }

        public ReactiveCommand<NavigateIconInfo, IRoutableViewModel> NaviChangeCommand { get; }
        public ReactiveCommand<NavigateIconInfo, Unit> NaviHideCommand { get; }
        public ReactiveCommand<NavigateIconInfo, Unit> NaviShowCommand { get; }
        public ReactiveCommand<NavigateIconInfo, Unit> NaviHideOrShowCommand { get; }

        public ReactiveCommand<IApplicationContext, Unit> CurrentDirectoryPathChangedCommand { get; set; }





        private GridLength preNavWith { get; set; }



        private GridLength navWith = new GridLength(350);


        public GridLength NavWidth
        {
            get { return navWith; }
            set { this.RaiseAndSetIfChanged(ref this.navWith, value); }
        }

    }
}