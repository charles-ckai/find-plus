using find_plus.Common.Search;
using find_plus.Search.Common;
using Syncfusion.OCRProcessor;
using Syncfusion.Pdf;
using Syncfusion.Pdf.Exporting;
using Syncfusion.Pdf.Parsing;

namespace find_plus.Search.Searchs
{
	public class PdfSearch : SearchBase, ISearch
	{
		public PdfSearch( SearchManager searchManager) : base( searchManager)
		{
		}

		public static string[] Extensions =>new string[] { ".pdf"};

		public void StartSearch(SearchFileInfo searchFileInfo)
		{
			fileInfo=searchFileInfo;
			if (!File.Exists(fileInfo.FullPath)) return;
			
			using (OCRProcessor processor = new OCRProcessor())
			{
				//Load the PDF document.
				FileStream docStream = new FileStream(fileInfo.FullPath, FileMode.Open, FileAccess.Read);

				var analyzer = new PdfDocumentAnalyzer(docStream);

				//Get the syntax errors.
				var result = analyzer.AnalyzeSyntax();
				analyzer.Close();
				//Check whether the document is corrupted or not.
				if (result.IsCorrupted)
				{
					
					return;
				}
                //Load the PDF document.
                var loadedDocument = new PdfLoadedDocument(docStream);
				
				//Set OCR language.
				processor.Settings.Language = Languages.English;
				//Set OCR page auto detection rotation.
				processor.Settings.PageSegment = PageSegMode.AutoOsd;
				//Perform OCR with input document and tessdata (Language packs).
				

				// Loading page collections
				var loadedPages = loadedDocument.Pages;


				for (int i = 0; i < loadedPages.Count; i++)
				{
					var page = loadedDocument.Pages[i];
					var lineCollection = new TextLineCollection();

					// Extract text from the first page
					_ = page.ExtractText(out lineCollection);
					// Gets each line from the collection
					foreach (var line in lineCollection.TextLine)
					{

						// Gets bounds of the line
						Syncfusion.Drawing.RectangleF lineBounds = line.Bounds;
						// Gets text in the line
						string text = line.Text;
						// Gets collection of the words in the line
						var textWordCollection = line.WordCollection;
						var results = TextSearchUtil.GetSearchMatches(text, fileInfo).Where(x => x != null);

						foreach (var res in results)
						{
							res.PageNumber = i+1;
							AddMatch(res);
						}
					}

					var  extractedImages = page.ExtractImages();
					if(extractedImages != null && extractedImages.Length > 0)
					{
						foreach (var item in extractedImages)
						{
							OCRLayoutResult layoutResult = new OCRLayoutResult();
							processor.PerformOCR(item.ImageStream, @"Tessdata/", out layoutResult);
							foreach (var pageIn in layoutResult.Pages)
							{
								//Get each OCR'ed line and its bounds.
								foreach (Line line in pageIn.Lines)
								{
									string text = line.Text;
									var bounds = line.Rectangle;

									var results = TextSearchUtil.GetSearchMatches(text, fileInfo).Where(x => x != null);

									foreach (var res in results)
									{
										res.PageNumber = i + 1;
										AddMatch(res);
									}
								}
							}
						}
					}

				}
				
				//Close the document.
				loadedDocument.Close(true);
				docStream.Close();
			}
			
		}
	}
}
