using Syncfusion.Windows.Controls.RichTextBoxAdv;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls.Primitives;

namespace find_plus.Desktop.Views.Contents
{
	/// <summary>
	/// Represents the extension class for SfRichTextBoxAdv.
	/// </summary>
	public class SfRichTextBoxAdvExtension : SfRichTextBoxAdv
	{
		#region Fields
		

		public event EventHandler ApplyTemplateEvent;
		#endregion

		#region Properties
		/// <summary>
		    /// Gets or sets the verical scrollbar value.
		    /// </summary>
		public double VScrollValue
		{
			get
			{
				if (VerticalScrollBar != null)
					return VerticalScrollBar.Value;
				return 0;
			}
			set
			{
				if (VerticalScrollBar != null)
					VerticalScrollBar.Value = value;
			}
		}
		/// <summary>
		    /// Gets or sets the horizontal scrollbar value.
		    /// </summary>
		public double HScrollValue
		{
			get
			{
				if (HorizontalScrollBar != null)
					return HorizontalScrollBar.Value;
				return 0;
			}
			set
			{
				if (HorizontalScrollBar != null)
					HorizontalScrollBar.Value = value;
			}
		}
		/// <summary>
		    /// Gets the vertical scroll bar maximum value.
		    /// </summary>
		public double VScrollMaxValue
		{
			get
			{
				if (VerticalScrollBar != null)
					return VerticalScrollBar.Maximum;
				return 0;
			}
		}
		/// <summary>
		    /// Gets the horizontal scroll bar maximum value.
		    /// </summary>
		public double HScrollMaxvalue
		{
			get
			{
				if (HorizontalScrollBar != null)
					return HorizontalScrollBar.Maximum;
				return 0;
			}
		}
		#endregion

		#region Constructor
		/// <summary>
		    /// Initializes the instance of SfRichTextBoxAdvExtension class.
		    /// </summary>
		public SfRichTextBoxAdvExtension()
		{
			// Wires the Loaded event.
			
		}

		#endregion
		#region Events
		
	
		public override void OnApplyTemplate()
		{
			base.OnApplyTemplate();
			
			ApplyTemplateEvent?.Invoke(null,null);
		}
		#endregion

		#region Implementation
		/// <summary>
		    /// Do the vertical scroll.
		    /// </summary>
		    /// <param name="deltaValue"></param>
		public void DoVerticalScroll(double deltaValue)
		{
			if (deltaValue != 0 && VerticalScrollBar != null)
			{
				double previousValue = VScrollValue;
				if (previousValue + deltaValue <= VScrollMaxValue)
					VScrollValue = previousValue + deltaValue;
				else
					VScrollValue = VScrollMaxValue;
			}
		}
		/// <summary>
		    /// Do the horizontal scroll
		    /// </summary>
		    /// <param name="deltaValue"></param>
		public void DoHorizontalScroll(double deltaValue)
		{
			if (deltaValue != 0 && HorizontalScrollBar != null)
			{
				double previousValue = HScrollValue;
				if (previousValue + deltaValue <= HScrollMaxvalue)
					HScrollValue = previousValue + deltaValue;
				else
					HScrollValue = HScrollMaxvalue;
			}
		}
		/// <summary>
		    /// Disposes the instance.
		    /// </summary>
		public void Dispose()
		{
		
			base.Dispose();
		}
		#endregion
	}
}