using Avalonia.Controls;
using find_plus.Models.Navigates;
using find_plus.ViewModels.Navigate;
using ReactiveUI;
using System;
using System.Reactive;

namespace find_plus.ViewModels
{
	public class MainViewModel : ReactiveObject, IScreen
	{
		public RoutingState Router { get; } = new RoutingState();
		public MainViewModel()
		{
			NaviChangeCommand = ReactiveCommand.CreateFromObservable<NavigateIconInfo, IRoutableViewModel>((selectItem) =>
			{
				if (NavWidth.Value == 0)
					NaviShowCommand?.Execute().Subscribe();
				switch (selectItem.index)
				{
					case 0:
						return Router.Navigate.Execute(new DirectoryViewModel(this));
					case 1:
						return Router.Navigate.Execute(new SearchViewModel(this));
					default:
						throw new ArgumentOutOfRangeException(nameof(selectItem));

				};

				
			});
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
			MessageBus.Current.Listen<NavigateIconInfo>("navChanged").InvokeCommand(NaviChangeCommand);
			MessageBus.Current.Listen<NavigateIconInfo>("Hide").InvokeCommand(NaviHideCommand);
			MessageBus.Current.Listen<NavigateIconInfo>("Show").InvokeCommand(NaviShowCommand);
			MessageBus.Current.Listen<NavigateIconInfo>("HideOrShow").InvokeCommand(NaviHideOrShowCommand);

			Router.Navigate.Execute(new DirectoryViewModel(this));
		}

		public ReactiveCommand<NavigateIconInfo, IRoutableViewModel> NaviChangeCommand { get; }
		public ReactiveCommand<NavigateIconInfo, Unit> NaviHideCommand { get; }
		public ReactiveCommand<NavigateIconInfo, Unit> NaviShowCommand { get; }
		public ReactiveCommand<NavigateIconInfo, Unit> NaviHideOrShowCommand { get; }






		private GridLength preNavWith { get; set; }



		private GridLength navWith = new GridLength(200);


		public GridLength NavWidth
		{
			get { return navWith; }
			set { this.RaiseAndSetIfChanged(ref this.navWith, value); }
		}

	}
}