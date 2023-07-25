using find_plus.Assets.Localization;
using find_plus.Models.Navigates;
using ReactiveUI;
using System.Collections.ObjectModel;
using System.Linq;
using System.Reactive;

namespace find_plus.ViewModels.Navigate
{


    public class NavigateViewModel : ReactiveObject
    {



        private NavigateIconInfo selectNav;

        public NavigateIconInfo SelectNav
        {
            get { return selectNav; }
            set
            {
                this.RaiseAndSetIfChanged(ref selectNav, value);
                MessageBus.Current.SendMessage(value, "navChanged");
            }
        }


        public ObservableCollection<NavigateIconInfo> NavigateIcons { get; set; } = new ObservableCollection<NavigateIconInfo>();

        public ReactiveCommand<NavigateIconInfo, Unit> NavClickCommand { get; }

#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        public NavigateViewModel()
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        {

            NavigateIcons.Add(new NavigateIconInfo { index = 0, Tip = Resources.Explorer, Icon = "Settings" });
            NavigateIcons.Add(new NavigateIconInfo { index = 1, Tip = Resources.Search, Icon = "Search" });
            SelectNav = NavigateIcons.First();

            NavClickCommand = ReactiveCommand.Create<NavigateIconInfo>((param) =>
            {
                if (param == SelectNav)
                {
                    MessageBus.Current.SendMessage(param, "HideOrShow");

                }
                else
                {
                    SelectNav = param;
                }
            });
        }
    }
}
