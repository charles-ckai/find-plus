using Avalonia.Input;
using Avalonia.Media;
using find_plus.Assets.Localization;
using find_plus.Models.Navigates;
using Material.Icons.Avalonia;
using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Reactive;
using System.Text;
using System.Threading.Tasks;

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

		public NavigateViewModel()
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
					SelectNav=param;
				}
			});
		}
	}
}
