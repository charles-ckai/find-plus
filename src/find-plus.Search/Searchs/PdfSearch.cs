using find_plus.Common.Search;
using Syncfusion.Pdf.Parsing;
using Syncfusion.Pdf;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Drawing;
using Syncfusion.Pdf.Exporting;
using Syncfusion.OCRProcessor;

namespace find_plus.Search.Searchs
{
	public class PdfSearch : SearchBase, ISearch
	{
		public PdfSearch(SearchFileInfo searchFileInfo, SearchManager searchManager, CancellationToken cancellationToken) : base(searchFileInfo, searchManager, cancellationToken)
		{
		}

		public static string[] Extensions =>new string[] { ".pdf"};

		public void StartSearch()
		{
			if (!File.Exists(fileInfo.FullPath)) return;
			using (OCRProcessor processor = new OCRProcessor())
			{
				//Load the PDF document.
				FileStream docStream = new FileStream(fileInfo.FullPath, FileMode.Open, FileAccess.Read);
				//Load the PDF document.
				PdfLoadedDocument loadedDocument = new PdfLoadedDocument(docStream);
				
				//Set OCR language.
				processor.Settings.Language = Languages.English;
				//Set OCR page auto detection rotation.
				processor.Settings.PageSegment = PageSegMode.AutoOsd;
				//Perform OCR with input document and tessdata (Language packs).
				

				// Loading page collections
				PdfLoadedPageCollection loadedPages = loadedDocument.Pages;


				for (int i = 0; i < loadedPages.Count; i++)
				{
					PdfPageBase page = loadedDocument.Pages[i];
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
						List<TextWord> textWordCollection = line.WordCollection;
						var index = line.Text.IndexOf(fileInfo.Keywords, fileInfo.MatchCase ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase);

						if (index <= -1) continue;

						var result = new SearchMatch()
						{
							BeforeString = line.Text.Substring(index > 10 ? index - 10 : 0, index + 1),
							PageNumber = i+1,
							MatchString = line.Text.Substring(index, fileInfo.Keywords.Length),
							AfterString = line.Text.Substring(index, index + 10 > line.Text.Length ? line.Text.Length - index : 10),

						};
						AddMatch(result);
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
									var index = line.Text.IndexOf(fileInfo.Keywords, fileInfo.MatchCase ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase);

									if (index <= -1) continue;

									var result = new SearchMatch()
									{
										BeforeString = line.Text.Substring(index > 10 ? index - 10 : 0, index + 1),
										PageNumber = i + 1,
										MatchString = line.Text.Substring(index, fileInfo.Keywords.Length),
										AfterString = line.Text.Substring(index, index + 10 > line.Text.Length ? line.Text.Length - index : 10),

									};
									AddMatch(result);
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
