
using CommunityToolkit.Mvvm.ComponentModel;
using find_plus.Common.Models;
using find_plus.Common.Search;
using find_plus.Convert;
using Syncfusion.DocIO;
using Syncfusion.DocIO.DLS;
using Syncfusion.DocToPDFConverter;
using Syncfusion.ExcelToPdfConverter;
using Syncfusion.Pdf;
using Syncfusion.Pdf.Graphics;
using Syncfusion.Pdf.Parsing;
using Syncfusion.Presentation;
using Syncfusion.PresentationToPdfConverter;
using Syncfusion.UI.Xaml.Controls.Barcode;
using Syncfusion.XlsIO;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using Pdf = Syncfusion.Pdf.Parsing;
namespace find_plus.Desktop.ViewModels
{
	public partial class PdfViewerViewModel : ObservableRecipient
	{
		private Stream filePath;

		public Stream FilePath
		{
			get { return filePath; }
			set { filePath = value; OnPropertyChanged(nameof(FilePath)); }
		}

		[ObservableProperty]
		private string message;

		public PdfViewInfo InitFile { get; set; }
		public PdfViewerViewModel(PdfViewInfo initFile)
		{
			Task.Run(() =>
			{
				try
				{
					//Create a new instance for the PDF analyzer.


					InitFile = initFile;

					var extension = Path.GetExtension(initFile.Path);


					var fileExtension = extension.ToLower().Trim();
					if (fileExtension == ".pdf")
					{
						var analyzer = new PdfDocumentAnalyzer(initFile.Path);

						//Get the syntax errors.
						var result = analyzer.AnalyzeSyntax();
						analyzer.Close();
						//Check whether the document is corrupted or not.
						if (result.IsCorrupted)
						{
							StringBuilder builder = new StringBuilder();
							builder.AppendLine(Resources.Localization.Resources.The_PDF_document_is_corrupted_);
							int count = 1;
							foreach (PdfException exception in result.Errors)
							{
								builder.AppendLine(count++.ToString() + ": " + exception.Message);
							}
							Message = builder.ToString();
							return;
						}
					}


					var stream = new MemoryStream();
					MemoryStream fileStream = null;

					var fsStream = ConvertFactory.Instance.ConvertToPdf(InitFile.Path);

					if (fsStream == null) return;


					PdfLoadedDocument document = new PdfLoadedDocument(fsStream);
					if (InitFile.Matchs != null && InitFile.Matchs.Count > 0)
					{
						var matchs = new List<SearchPdfMatch>();

						foreach (var item in InitFile.Matchs)
						{
							matchs.Add((SearchPdfMatch)item);
						}
						// Enable the redaction mode.
						var pageGroup = matchs.GroupBy(x => x.PageNumber).ToDictionary(x => x.Key, y => y.Select(a => a).ToList());

						foreach (var page in pageGroup)
						{
							var pageInfo = document.Pages[page.Key - 1];

							var rectangles = new List<System.Drawing.RectangleF>();
							foreach (var match in page.Value)
							{
								pageInfo.Graphics.DrawRectangle(PdfPens.Red, new System.Drawing.RectangleF(match.LineRectangle.X, match.LineRectangle.Y, match.LineRectangle.Width, match.LineRectangle.Height));
							}

							// Appends regions to the existing marked regions, marking regions if it does not already exist.
						}
					};

					document.Save(stream);
					stream.Flush();
					stream.Seek(0, SeekOrigin.Begin);
					fileStream?.Close();
					document.Clone();


					FilePath = stream;
				}
				catch (Exception e)
				{

					throw;
				}
			});

		}
	}
}
