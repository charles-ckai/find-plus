using find_plus.Common.Search;
using find_plus.Convert;
using find_plus.Search.Common;
using Syncfusion.OCRProcessor;
using Syncfusion.Pdf;
using Syncfusion.Pdf.Exporting;
using Syncfusion.Pdf.Parsing;
using System.Diagnostics;
using System.Drawing;

namespace find_plus.Search.Searchs
{
	public class PdfSearch : SearchBase, ISearch
	{
		public PdfSearch(SearchManager searchManager) : base(searchManager)
		{
		}

		public static string[] Extensions => new string[] { ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx" };

		public void StartSearch(SearchFileInfo searchFileInfo, CancellationToken cancellationToken)
		{
			fileInfo = searchFileInfo;
			if (!File.Exists(fileInfo.FullPath)) return;
			if (cancellationToken.IsCancellationRequested) return;
			var extension = Path.GetExtension(fileInfo.FullPath);
			var fileExtension = extension.ToLower().Trim();
			if (fileExtension == ".pdf")
			{
				var analyzer = new PdfDocumentAnalyzer(fileInfo.FullPath);

				//Get the syntax errors.
				var result = analyzer.AnalyzeSyntax();
				analyzer.Close();
				//Check whether the document is corrupted or not.
				if (result.IsCorrupted)
				{
					return;
				}
			}



			using (OCRProcessor processor = new OCRProcessor())
			{

				var docStream = ConvertFactory.Instance.ConvertToPdf(fileInfo.FullPath);

				if (docStream == null) return;

				//Load the PDF document.

				//Load the PDF document.
				using var loadedDocument = new PdfLoadedDocument(docStream);

				//Set OCR language.
				processor.Settings.Language = Languages.English + "+" + Languages.Chinese;
				//Set OCR page auto detection rotation.
				processor.Settings.PageSegment = PageSegMode.AutoOsd;
				//Perform OCR with input document and tessdata (Language packs).


				// Loading page collections
				var loadedPages = loadedDocument.Pages;


				for (int i = 0; i < loadedPages.Count; i++)
				{
					if (cancellationToken.IsCancellationRequested) break;

					try
					{
						var page = loadedDocument.Pages[i];
						var lineCollection = new TextLines();

						// Extract text from the first page
						var allText = page.ExtractText(out lineCollection);
						// Gets each line from the collection
						foreach (var line in lineCollection)
						{
							if (cancellationToken.IsCancellationRequested) break;

							// Gets bounds of the line
							var lineBounds = line.Bounds;
							// Gets text in the line
							string text = line.Text;
							// Gets collection of the words in the line
							var textWordCollection = line.WordCollection;
							var results = TextSearchUtil.GetSearchMatches(text, fileInfo).Where(x => x != null);
							foreach (var res in results)
							{
								res.PageNumber = i + 1;
								res.LineRectangle = new Rectangle((int)lineBounds.X, (int)lineBounds.Y, (int)lineBounds.Width, (int)lineBounds.Height);
								AddMatch(res);
							}
						}

						var extractedImages = page.ExtractImages();

						if (extractedImages == null || extractedImages.Length <= 0) continue;



						foreach (var item in extractedImages)
						{
							if (cancellationToken.IsCancellationRequested) break;

#if DEBUG
							Stopwatch stopwatch = new Stopwatch();
							stopwatch.Start();
#endif

							OCRLayoutResult layoutResult = new OCRLayoutResult();
							processor.PerformOCR(new Bitmap(item), @"Tessdata/", out layoutResult);
#if DEBUG

							stopwatch.Stop();
							Debug.WriteLine(fileInfo.FullPath + $"pic 转换时间" + stopwatch.ElapsedMilliseconds);
#endif
							foreach (var pageIn in layoutResult.Pages)
							{
								if (cancellationToken.IsCancellationRequested) break;

								//Get each OCR'ed line and its bounds.
								foreach (Line line in pageIn.Lines)
								{
									if (cancellationToken.IsCancellationRequested) break;

									string text = line.Text;

									var bounds = line.Rectangle;

									var results = TextSearchUtil.GetSearchMatches(text, fileInfo).Where(x => x != null);

									foreach (var res in results)
									{
										res.PageNumber = i + 1;
										res.IsPic = true;
										res.LineRectangle = bounds;
										AddMatch(res);
									}
								}
							}
						}

					}
					catch (Exception e)
					{


					}
					finally
					{

						GC.Collect();
					}
				}
				loadedDocument.Close();

				docStream.Close();
				processor.Dispose();
			}

		}
	}
}
