using Avalonia.Controls;

namespace find_plus.Views
{
	public partial class MainWindow : Window
	{

		public static Window Instance { get;private set; }
		public MainWindow()
		{
			
			InitializeComponent();
			Instance=this;

		}

	}
}