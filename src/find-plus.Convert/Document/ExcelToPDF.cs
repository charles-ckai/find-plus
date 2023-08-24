using Syncfusion.ExcelToPdfConverter;
using Syncfusion.XlsIO;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Convert.Document
{
	public class ExcelToPDF : IDocumentConvert
	{
		public Stream ConvertToPDf(string fullPath)
		{
			using (var fs = new FileStream(fullPath, FileMode.Open))
			{

				using (ExcelEngine excelEngine = new ExcelEngine())
				{
					IApplication application = excelEngine.Excel;
					application.DefaultVersion = ExcelVersion.Xlsx;
					IWorkbook workbook = application.Workbooks.Open(fs);
					ExcelToPdfConverterSettings settings = new ExcelToPdfConverterSettings();
					settings.LayoutOptions = LayoutOptions.FitAllColumnsOnOnePage;
					settings.DisplayGridLines = GridLinesDisplayStyle.Visible;
					//Initialize ExcelToPdfConverter
					ExcelToPdfConverter converter = new ExcelToPdfConverter(workbook);
					var pdfDocument = converter.Convert(settings);
					var fileStream = new MemoryStream();
					//Saves the PDF document
					pdfDocument.Save(fileStream);
					fileStream.Flush();
					fileStream.Seek(0, SeekOrigin.Begin);
					pdfDocument.Close();
					return fileStream;
				}
			}
		}
	}
}
