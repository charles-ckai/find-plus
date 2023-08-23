using find_plus.Common.Models;
using find_plus.Common.Search;
using find_plus.Desktop.ViewModels;
using System;
using System.Linq;
using System.Windows.Controls;

namespace find_plus.Desktop.Views.Contents
{
	/// <summary>
	/// PdfViewer.xaml 的交互逻辑
	/// </summary>
	public partial class PdfViewer : BaseContentView, IDisposable
	{

		private PdfViewInfo _pdfViewInfo;
		public PdfViewer(PdfViewInfo pdfViewInfo)
		{

			_pdfViewInfo = pdfViewInfo;


			InitializeComponent();

			DataContext = new PdfViewerViewModel(pdfViewInfo);
			pdfviewer.ToolbarSettings.ShowFileTools = false;
			pdfviewer.ToolbarSettings.ShowAnnotationTools = false;

			if (pdfViewInfo.Matchs != null && pdfViewInfo.Matchs.Count > 0)
			{
				pdfviewer.Loaded += (sender, e) =>
				{
					pdfviewer.SearchText(pdfViewInfo.Matchs.FirstOrDefault()?.MatchString,);

				};
				
			}

#if !DEBUG
pdfviewer1.EnableNotificationBar = false;
#endif
		}



		//protected override void OnInitialized(EventArgs e)
		//{
		//    base.OnInitialized(e);
		//    this.Dispatcher.Invoke(new Action(() => { pdfviewer1.Load(_pdfViewInfo.Path); }));


		//}

		public void Dispose()
		{
			pdfviewer.Unload(true);

			pdfviewer = null;
			if (this.DataContext is PdfViewerViewModel pdfViewerViewModel)
			{

				pdfViewerViewModel.FilePath.Close();

				this.DataContext = null;
			}

			// Suppress finalization.
			GC.SuppressFinalize(this);
		}

		public override void GoToLine(SearchMatch match)
		{
		}

		public override void GoToPage(SearchMatch match)
		{
			pdfviewer.GotoPage(match.PageNumber);
		}
	}
}
